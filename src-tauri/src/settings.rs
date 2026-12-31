//! 设置页用到的数据与修改。改完立即生效，没有保存按钮。
use crate::store::{short_path, split_source, Excluded, Settings, Shared, Snippet};
use crate::{clipboard, diag, files, overlay, panel, platform, web};
use launcher_core::history::ClipKind;
use launcher_core::snippet;
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

#[derive(Serialize)]
pub struct View {
    autostart: bool,
    theme: String,
    engine: String,
    /// （自动粘贴，录屏）；Windows 不需要授权
    permissions: Option<(bool, bool)>,
    version: String,
    data_dir: String,
    clip_on: bool,
    clip_error: Option<String>,
    clip_count: usize,
    keep_days: u32,
    keep_count: u32,
    excluded: Vec<Excluded>,
    /// 可以加入排除名单的应用
    candidates: Vec<Excluded>,
    files_on: bool,
    /// （完整路径，显示用的短路径，能否读取）
    dirs: Vec<(String, String, bool)>,
    file_count: usize,
    files_full: bool,
    scanning: bool,
    snippets: Vec<Snippet>,
    /// 录屏时录下鼠标；Windows 用系统工具录，没有这个选项
    record: Option<bool>,
    capture_dir: String,
}

#[tauri::command(async)]
pub fn settings_get(app: AppHandle, store: State<Shared>) -> View {
    let autostart = !diag::selftest() && app.autolaunch().is_enabled().unwrap_or(false);
    let running = platform::running_apps();
    let capture_dir = crate::capture::folder(&app).map(|d| short_path(&d)).unwrap_or_default();
    let store = store.lock().unwrap();
    let s = &store.settings;
    let mut candidates: Vec<Excluded> = store.clips.iter().filter_map(|c| c.entry.source.as_deref()).map(split_source)
        .map(|(id, name)| Excluded { id: id.into(), name: name.into() })
        .chain(running.into_iter().map(|(id, name)| Excluded { id, name }))
        .filter(|a| !a.id.starts_with("com.protool.") && !s.excluded.iter().any(|e| e.id == a.id) && !clipboard::always_excluded(&a.id))
        .collect();
    candidates.sort_by(|a, b| a.id.cmp(&b.id));
    candidates.dedup_by(|a, b| a.id == b.id);
    candidates.sort_by_key(|a| a.name.to_lowercase());
    View {
        autostart,
        theme: s.theme.clone(),
        engine: s.engine.clone(),
        permissions: platform::permissions(),
        version: app.package_info().version.to_string(),
        data_dir: short_path(&store.dir.to_string_lossy()),
        clip_on: s.clip_enabled && !s.clip_paused && store.history.is_some(),
        clip_error: store.history_error.clone(),
        clip_count: store.clips.len(),
        keep_days: s.keep_days,
        keep_count: s.keep_count,
        excluded: s.excluded.clone(),
        candidates,
        files_on: s.file_dirs.is_some(),
        dirs: s.file_dirs.iter().flatten().map(|d| (d.clone(), short_path(d), !store.files.denied.contains(d))).collect(),
        file_count: store.files.files.len(),
        files_full: store.files.full,
        scanning: files::scanning(),
        snippets: store.snippets.clone(),
        record: cfg!(target_os = "macos").then_some(s.rec_cursor),
        capture_dir,
    }
}

fn change(app: &AppHandle, f: impl FnOnce(&mut Settings)) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let mut store = shared.lock().unwrap();
    f(&mut store.settings);
    store.save()
}

pub fn apply_theme(app: &AppHandle) {
    let theme = match app.state::<Shared>().lock().unwrap().settings.theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || handle.set_theme(theme));
}

pub fn enable_files(app: &AppHandle) -> Result<(), String> {
    let dirs = files::default_dirs(app);
    change(app, |s| s.file_dirs = Some(dirs))?;
    files::restart(app);
    Ok(())
}

/// 返回一句要用户确认的话时，设置还没有改；带 confirmed 再调用一次才改。
#[tauri::command(async)]
pub fn settings_set(app: AppHandle, name: String, value: Value, confirmed: bool) -> Result<Option<String>, String> {
    let text = value.as_str().unwrap_or_default().to_string();
    let on = value.as_bool().unwrap_or_default();
    match name.as_str() {
        "autostart" => {
            if diag::selftest() { return Ok(None); }
            let auto = app.autolaunch();
            if on { auto.enable() } else { auto.disable() }.map_err(|e| format!("没有改成功：{e}"))?;
        }
        "theme" if ["auto", "light", "dark"].contains(&text.as_str()) => { change(&app, |s| s.theme = text)?; apply_theme(&app); }
        "engine" if web::known(&text) => change(&app, |s| s.engine = text)?,
        "clip" if on => clipboard::enable(&app, true)?,
        "clip" => change(&app, |s| s.clip_paused = true)?,
        "keep_days" | "keep_count" => {
            let number = text.parse::<u32>().map_err(|_| "数值无效")?;
            if name == "keep_count" && !(1..=5000).contains(&number) { return Err("数值无效".into()); }
            let shared = app.state::<Shared>();
            let mut store = shared.lock().unwrap();
            let mut keep = store.settings.keep();
            if name == "keep_days" { keep.days = number.into() } else { keep.count = number.into() }
            if let (Some(h), false) = (&store.history, confirmed) {
                let gone = h.would_prune(crate::store::now(), keep).map_err(|e| e.to_string())?;
                if gone > 0 { return Ok(Some(format!("将永久删除 {gone} 条超出范围的记录"))); }
            }
            if name == "keep_days" { store.settings.keep_days = number } else { store.settings.keep_count = number }
            store.save()?;
            store.reload_clips()?;
        }
        "exclude" => {
            let new: Excluded = serde_json::from_value(value).map_err(|_| "应用无效")?;
            change(&app, |s| if !s.excluded.iter().any(|e| e.id == new.id) { s.excluded.push(new) })?;
        }
        "include" => change(&app, |s| s.excluded.retain(|e| e.id != text))?,
        "files" if on => enable_files(&app)?,
        "files" => { change(&app, |s| s.file_dirs = None)?; files::restart(&app); }
        "dir_remove" => {
            change(&app, |s| if let Some(d) = &mut s.file_dirs { d.retain(|d| *d != text) })?;
            files::restart(&app);
        }
        "dir_add" => {
            use tauri_plugin_dialog::DialogExt;
            let Some(dir) = app.dialog().file().set_title("选择要搜索的文件夹").blocking_pick_folder() else { return Ok(None) };
            let dir = dir.into_path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
            change(&app, |s| { let d = s.file_dirs.get_or_insert_default(); if !d.contains(&dir) { d.push(dir) } })?;
            files::restart(&app);
        }
        "rec_countdown" => change(&app, |s| s.rec_countdown = on)?,
        "rec_cursor" => change(&app, |s| s.rec_cursor = on)?,
        "capture_pick" => { crate::capture::choose_folder(&app)?; }
        "capture_dir" => tauri_plugin_opener::open_path(crate::capture::folder(&app)?, None::<&str>).map_err(|e| format!("无法打开：{e}"))?,
        "permission" => platform::open_permission(&text)?,
        "data_dir" => {
            let dir = app.state::<Shared>().lock().unwrap().dir.clone();
            tauri_plugin_opener::open_path(dir, None::<&str>).map_err(|e| format!("无法打开：{e}"))?;
        }
        _ => return Err("未知设置".into()),
    }
    let _ = app.emit("settings-changed", ());
    Ok(None)
}

/// id 为 0 时新建，否则修改。
#[tauri::command(async)]
pub fn snippet_save(app: AppHandle, snippet: Snippet, store: State<Shared>) -> Result<u64, String> {
    let mut new = Snippet { keyword: snippet.keyword.trim().into(), title: snippet.title.trim().into(), ..snippet };
    if new.body.is_empty() { return Err("请填写内容".into()); }
    if new.keyword.contains(char::is_whitespace) { return Err("短码里不能有空格".into()); }
    if new.title.is_empty() { new.title = new.body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(30).collect(); }
    let mut store = store.lock().unwrap();
    let mut list = store.snippets.clone();
    if !new.keyword.is_empty() {
        if let Some(other) = list.iter().find(|s| s.id != new.id && s.keyword.eq_ignore_ascii_case(&new.keyword)) {
            return Err(format!("短码 {} 已经用于“{}”", new.keyword, other.title));
        }
    }
    if new.id == 0 { new.id = list.iter().map(|s| s.id).max().unwrap_or(0) + 1; }
    let id = new.id;
    match list.iter_mut().find(|s| s.id == id) { Some(old) => *old = new, None => list.push(new) }
    store.save_snippets(list)?;
    drop(store);
    let _ = app.emit("settings-changed", ());
    Ok(id)
}

#[tauri::command(async)]
pub fn snippet_delete(app: AppHandle, id: u64, store: State<Shared>) -> Result<(), String> {
    let mut store = store.lock().unwrap();
    let list = store.snippets.iter().filter(|s| s.id != id).cloned().collect();
    store.save_snippets(list)?;
    drop(store);
    let _ = app.emit("settings-changed", ());
    Ok(())
}

pub fn expand(template: &str, clipboard: &str, values: &[(String, String)]) -> String {
    snippet::expand(template, |f| chrono::Local::now().format(f).to_string(), clipboard, values)
}

/// 面板右侧的预览。不读取剪贴板，只显示占位。
#[tauri::command(async)]
pub fn snippet_preview(id: u64, values: Vec<(String, String)>, store: State<Shared>) -> Result<String, String> {
    let store = store.lock().unwrap();
    let s = store.snippets.iter().find(|s| s.id == id).ok_or("这条短语已不存在")?;
    Ok(expand(&s.body, "〔剪贴板内容〕", &values))
}

// ---- 打开设置窗口时要显示哪一页 ----

#[derive(Clone, Default, Serialize)]
pub struct Target { page: String, snippet: Option<u64>, body: Option<String> }
static TARGET: Mutex<Option<Target>> = Mutex::new(None);

pub fn open(app: &AppHandle, page: &str, snippet: Option<u64>, body: Option<String>) -> Result<(), String> {
    *TARGET.lock().unwrap() = Some(Target { page: page.into(), snippet, body });
    panel::hide(app, false); // 先收起面板，否则收起时设置窗口会丢掉焦点
    overlay::open_settings(app)?;
    let _ = app.emit("settings-target", ()); // 窗口已经开着时，通知它换页
    Ok(())
}

#[tauri::command]
pub fn settings_target() -> Option<Target> { TARGET.lock().unwrap().take() }

/// 把一条文本历史存成短语：带着内容打开编辑页。
pub fn snippet_from_clip(app: &AppHandle, kind: ClipKind, text: String) -> Result<(), String> {
    if kind != ClipKind::Text { return Err("此对象不支持该动作".into()); }
    open(app, "snippets", Some(0), Some(text))
}

// ---- 首次使用 ----

#[tauri::command]
pub fn first_run(store: State<Shared>) -> bool { !store.lock().unwrap().settings.guide_seen }

/// 正在记录剪贴板。没有时指引的最后一页才问要不要开
#[tauri::command]
pub fn clip_recording(store: State<Shared>) -> bool { store.lock().unwrap().settings.clip_enabled }

/// 看过或跳过了新手指引。选择开始记录时由界面另外调用 clip_on。
#[tauri::command(async)]
pub fn welcome_done(store: State<Shared>) -> Result<(), String> {
    let mut store = store.lock().unwrap();
    store.first_run = false;
    store.settings.guide_seen = true;
    store.save()
}
