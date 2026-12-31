#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod apps;
mod capture;
#[cfg(target_os = "macos")]
mod card;
mod clipboard;
mod commands;
mod diag;
mod dragout;
mod files;
mod hotkeys;
#[cfg(target_os = "macos")]
mod keyfile;
mod ocr;
mod overlay;
mod panel;
mod platform;
#[cfg(target_os = "macos")]
mod gif;
#[cfg(target_os = "macos")]
mod record;
mod settings;
mod store;
mod web;

use launcher_core::files::FileKind;
use launcher_core::history::ClipKind;
use serde::Serialize;
use std::path::PathBuf;
use store::{split_source, Row, Shared, Store};
use tauri::menu::{Menu, MenuItem};
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};

const LIMIT: usize = 50;
/// 登录时自动启动带的参数
const AT_LOGIN: &str = "--at-login";

// async：放到线程池执行，不占用界面线程
#[tauri::command(async)]
fn search(app: AppHandle, text: String, mode: String, kind: String, store: State<Shared>) -> Vec<Row> {
    if mode == "shot" { return store::shot_rows(&capture::folder(&app).unwrap_or_default(), &text, &kind); }
    let store = store.lock().unwrap();
    match mode.as_str() {
        "clip" => {}
        "file" => return store.search_files(&text, match kind.as_str() {
            "doc" => Some(FileKind::Document), "image" => Some(FileKind::Image), "folder" => Some(FileKind::Folder), _ => None,
        }, 100),
        "snip" => return store.search_snippets(&text),
        _ => return store.search_all(&text, LIMIT),
    }
    let kind = match kind.as_str() {
        "text" => Some(ClipKind::Text),
        "image" => Some(ClipKind::Image),
        "file" => Some(ClipKind::File),
        _ => None,
    };
    store.search_clips(&text, kind, 200)
}

#[tauri::command(async)]
fn run(app: AppHandle, id: String, action: actions::Action, confirmed: bool, values: Option<actions::Values>) -> Result<actions::Outcome, String> {
    actions::run(&app, &id, action, confirmed, values)
}

#[derive(Default, Serialize)]
struct Preview { text: Option<String>, image: Option<String>, info: Vec<(&'static str, String)> }

/// 剪贴板内容的预览。应用的预览只需要图标，由界面自己拼。
#[tauri::command(async)]
fn preview(id: i64, store: State<Shared>) -> Result<Preview, String> {
    const MAX_CHARS: usize = 20_000;
    let (entry, body) = {
        let store = store.lock().unwrap();
        let entry = store.clips.iter().find(|c| c.entry.id == id).ok_or("该记录已不存在")?.entry.clone();
        let body = store.history.as_ref().ok_or("剪贴板历史未打开")?.body(id).map_err(|e| e.to_string())?;
        (entry, body)
    };
    let mut out = Preview::default();
    match entry.kind {
        ClipKind::Image => {
            out.image = Some(overlay::data_url(&body));
        }
        kind => {
            let text = String::from_utf8_lossy(&body);
            if kind == ClipKind::Text { out.info.push(("字数", text.chars().count().to_string())); }
            out.text = Some(text.chars().take(MAX_CHARS).collect());
        }
    }
    if let Some(source) = &entry.source { out.info.push(("来源", split_source(source).1.into())); }
    Ok(out)
}

/// 列表里的图片缩略图。
#[tauri::command(async)]
fn clip_thumb(id: i64, store: State<Shared>) -> Option<String> {
    let body = store.lock().unwrap().history.as_ref()?.body(id).ok()?; // 解码较慢，不占着锁
    let small = image::load_from_memory_with_format(&body, image::ImageFormat::Png).ok()?.thumbnail(160, 88);
    let mut png = std::io::Cursor::new(Vec::new());
    small.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(overlay::data_url(png.get_ref()))
}

/// 截图和录像的缩略图。
#[tauri::command(async)]
fn shot_thumb(app: AppHandle, path: String) -> Option<String> {
    if !capture::is_own(&app, &path) { return None; }
    platform::thumbnail(&path, 160.0).map(|png| overlay::data_url(&png))
}

/// 文件预览：文本读开头 64KB，其他类型用系统缩略图。
#[tauri::command(async)]
fn file_preview(app: AppHandle, path: String, store: State<Shared>) -> Result<Preview, String> {
    let kind = if capture::is_own(&app, &path) { FileKind::Image } else { store.lock().unwrap().files.find(&path).ok_or("该文件已不在搜索范围内")?.kind };
    let meta = std::fs::metadata(&path).map_err(|_| "文件已被移走或删除")?;
    let mut out = Preview::default();
    // 内容还在云端的文件不去读，否则会触发下载
    if kind != FileKind::Folder && !platform::in_cloud(&meta) {
        out.text = head_text(&path);
        // GIF 直接给原文件，预览里就是动的；太大的只给一张图
        let moving = path.to_lowercase().ends_with(".gif") && meta.len() < 12_000_000;
        if moving { out.image = std::fs::read(&path).ok().map(|b| overlay::data_url(&b).replacen("image/png", "image/gif", 1)); }
        if out.text.is_none() && out.image.is_none() { out.image = platform::thumbnail(&path, 640.0).map(|png| overlay::data_url(&png)); }
    }
    let time = |t: std::io::Result<std::time::SystemTime>| t.ok().map(|t| platform::when(t.into()));
    if kind == FileKind::Folder || !capture::is_own(&app, &path) { out.info.push(("位置", store::short_path(&path))); }
    if kind != FileKind::Folder { out.info.push(("大小", platform::file_size(meta.len()))); }
    if let Some(t) = time(meta.modified()) { out.info.push(("修改时间", t)); }
    Ok(out)
}

fn head_text(path: &str) -> Option<String> {
    use std::io::Read;
    let mut data = Vec::new();
    std::fs::File::open(path).ok()?.take(64 * 1024).read_to_end(&mut data).ok()?;
    if data.is_empty() || data.contains(&0) || data.starts_with(b"%PDF") { return None; }
    match std::str::from_utf8(&data) {
        Ok(text) => Some(text.into()),
        // 正好从一个字中间截断不算错
        Err(e) if data.len() - e.valid_up_to() < 4 => Some(String::from_utf8_lossy(&data[..e.valid_up_to()]).into_owned()),
        Err(_) => None,
    }
}

#[tauri::command(async)]
fn icon(path: String, size: u32) -> Option<String> { platform::icon_png(&path, size.min(512) as f64).map(|png| overlay::data_url(&png)) }

#[tauri::command(async)]
fn app_info(id: String, store: State<Shared>) -> Result<Vec<(&'static str, String)>, String> {
    let path = store.lock().unwrap().apps.iter().find(|i| i.id == id).ok_or("该项已不存在")?.target.clone();
    // 装在“应用程序”里的不用说位置；装在别处的，同名时要靠它分辨
    let usual = std::path::Path::new(&path).parent().is_some_and(|p| ["/Applications", "/System/Applications", "/System/Applications/Utilities"].iter().any(|u| p == std::path::Path::new(u)));
    let mut info = if usual { Vec::new() } else { vec![("位置", store::short_path(&path))] };
    info.extend(platform::app_info(&path));
    Ok(info)
}

#[tauri::command]
fn hide(app: AppHandle) { panel::hide(&app, true) }

#[tauri::command]
fn set_pinned(on: bool) { panel::set_pinned(on) }

#[tauri::command]
fn set_mode(mode: String) { panel::set_mode(panel::Mode::parse(&mode)) }

#[tauri::command]
fn hotkeys_list(app: AppHandle) -> Vec<hotkeys::Info> { hotkeys::list(&app) }

#[tauri::command]
fn hotkeys_pause(app: AppHandle, on: bool) { if on { hotkeys::pause(&app) } else { hotkeys::register_all(&app) } }

#[tauri::command]
fn hotkeys_set(app: AppHandle, name: String, keys: Option<String>) -> Result<(), String> { hotkeys::set(&app, &name, keys) }

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let record = item("record", "录屏")?; // 录制中变成“停止录屏”
    #[cfg(target_os = "macos")]
    let gif = item("gif", "制作 GIF")?;
    let menu = Menu::with_items(app, &[
        &item("show", "显示面板")?, &item("clips", "剪贴板历史")?, &tauri::menu::PredefinedMenuItem::separator(app)?,
        &item("shot", "截图并标注")?, &record,
        #[cfg(target_os = "macos")]
        &gif,
        &tauri::menu::PredefinedMenuItem::separator(app)?,
        &item("settings", "设置…")?, &item("quit", "退出 Deft")?,
    ])?;
    #[cfg(target_os = "macos")]
    app.manage(capture::RecordItem(record));
    let mut tray = tauri::tray::TrayIconBuilder::with_id("main")
        .tooltip("Deft")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => panel::show(app, panel::Mode::All),
            "clips" => panel::show(app, panel::Mode::Clip),
            "shot" | "record" => hotkeys::pressed(app, event.id().as_ref()),
            #[cfg(target_os = "macos")]
            "gif" => if let Err(e) = capture::make_gif(app) { panel::show_message(app, &e, true); },
            "settings" => { let _ = settings::open(app, "", None, None); }
            "quit" => app.exit(0),
            _ => {}
        });
    // 菜单栏用单色线条，系统按深浅色自己上色；Windows 的托盘用应用图标
    #[cfg(target_os = "macos")]
    if let Ok(i) = image::load_from_memory(include_bytes!("../icons/tray.png")).map(|i| i.into_rgba8()) {
        let (w, h) = i.dimensions();
        tray = tray.icon(tauri::image::Image::new_owned(i.into_raw(), w, h)).icon_as_template(true);
    }
    #[cfg(windows)]
    if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
    tray.build(app)?;
    Ok(())
}

fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    if diag::isolated() {
        // 自测绝不碰用户的真实数据
        return Ok(std::env::var_os("PROTOOL_DATA_DIR").map_or_else(|| std::env::temp_dir().join("protool-selftest"), PathBuf::from));
    }
    app.path().app_local_data_dir()
}

fn main() {
    let mut builder = tauri::Builder::default();
    if !diag::isolated() {
        // 重复打开时只唤起已在运行的那个
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| panel::show(app, panel::Mode::All)));
    }
    let builder = builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![AT_LOGIN])))
        .manage(Shared::default())
        .manage(diag::Diag::default())
        .manage(overlay::Images::default())
        .invoke_handler(tauri::generate_handler![
            hotkeys_list, hotkeys_pause, hotkeys_set, search, run, preview, clip_thumb, shot_thumb, dragout::drag_out, file_preview, icon, app_info, hide, set_pinned, set_mode,
            settings::settings_get, settings::settings_set, settings::settings_target, settings::first_run, settings::clip_recording, settings::welcome_done,
            settings::snippet_save, settings::snippet_delete, settings::snippet_preview,
            overlay::settings_close,
            #[cfg(target_os = "macos")] overlay::region_state, #[cfg(target_os = "macos")] overlay::region_marked, #[cfg(target_os = "macos")] overlay::region_held,
            #[cfg(target_os = "macos")] overlay::region_ready, #[cfg(target_os = "macos")] overlay::region_done,
            #[cfg(target_os = "macos")] overlay::region_image, #[cfg(target_os = "macos")] overlay::region_use, #[cfg(target_os = "macos")] overlay::region_film,
            #[cfg(target_os = "macos")] overlay::hud_state, #[cfg(target_os = "macos")] overlay::hud_ready, #[cfg(target_os = "macos")] overlay::hud_act,
            overlay::window_image, overlay::edit_ready, overlay::edit_close, overlay::edit_done, overlay::edit_copy, overlay::edit_float, overlay::edit_ocr, overlay::float_scale, overlay::float_close,
            diag::record, diag::shown, diag::diag, diag::ui_ready, diag::ui_ready_selftest, diag::selftest_done, diag::test_say
        ])
        .on_window_event(|window, event| {
            match (event, window.label()) {
                (WindowEvent::Focused(false), "main") => panel::on_blur(window.app_handle()),
                #[cfg(target_os = "macos")]
                (WindowEvent::Focused(false), "region") => overlay::keep_keyboard(window.app_handle()),
                _ => {}
            }
        });
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    let app = builder.setup(|app| {
        #[cfg(target_os = "macos")]
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        let handle = app.handle().clone();
        *handle.state::<Shared>().lock().unwrap() = Store::load(data_dir(&handle)?);
        settings::apply_theme(&handle);
        panel::setup(&handle)?;
        setup_tray(&handle)?;
        std::thread::spawn(dragout::clean); // 上次意外退出时可能留下的
        hotkeys::register_all(&handle);
        // 打开应用就显示面板，不必先知道热键
        // 登录时自动启动的则不弹出来，除非是第一次使用
        let quiet = std::env::args().any(|a| a == AT_LOGIN) && !handle.state::<Shared>().lock().unwrap().first_run;
        if !diag::selftest() && !quiet { panel::show(&handle, panel::Mode::All); }

        // 扫描应用要读磁盘，打开历史可能等用户授权，都不阻塞启动
        std::thread::spawn(move || {
            let apps = if diag::selftest() && !diag::ui_test() { diag::fake_items() } else { apps::scan() };
            let enabled = {
                let shared = handle.state::<Shared>();
                let mut store = shared.lock().unwrap();
                store.apps = apps;
                if diag::selftest() && !diag::ui_test() { store.files.files = diag::fake_files(); }
                store.settings.clip_enabled
            };
            files::restart(&handle);
            if enabled {
                if let Err(e) = clipboard::enable(&handle, false) { eprintln!("{e}"); }
            }
        });
        Ok(())
    })
    .build(tauri::generate_context!())
    .expect("启动失败");
    app.run(|_app, event| match event {
        // 应用已在运行时，再次双击图标
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => panel::show(_app, panel::Mode::All),
        RunEvent::Exit => { dragout::clean(); capture::quit(); } // 正在录的先存好
        // 关掉最后一个贴图窗口时不退出；只有主动退出才带退出码
        RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
        _ => {}
    });
}
