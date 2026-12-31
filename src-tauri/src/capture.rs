//! 截图与录屏的流程。macOS 自己选区、自己录（见 record.rs），截图也在自己进程里取；Windows 调用系统截图工具。
use tauri::{AppHandle, Manager};

/// 默认文件夹的名字；改名前叫 OLD_NAMES，里面的旧文件仍然能找回
const NAME: &str = "Deft";
const OLD_NAMES: [&str; 2] = ["顺手", "ProTool"];
/// 去哪里找截图和录像：保存位置，加上改名前的默认文件夹
fn places(dir: &str) -> Vec<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(dir);
    let old = if dir.file_name().is_some_and(|n| n == NAME) { OLD_NAMES.map(|n| dir.with_file_name(n)).to_vec() } else { Vec::new() };
    std::iter::once(dir).chain(old).collect()
}

/// 截图和录像的保存位置：“图片/Deft”，或用户另选的文件夹。
pub fn folder(app: &AppHandle) -> Result<String, String> {
    // 另选的文件夹不见了（比如移动硬盘拔掉了）就先存回默认位置，不能让内容没地方放
    let chosen = app.state::<crate::store::Shared>().lock().unwrap().settings.capture_dir.clone();
    if let Some(dir) = chosen.filter(|d| std::path::Path::new(d).is_dir()) { return Ok(dir); }
    let dir = if crate::diag::isolated() {
        crate::data_dir(app).map_err(|e| e.to_string())?.join("capture")
    } else {
        app.path().picture_dir().map_err(|e| format!("找不到图片文件夹：{e}"))?.join(NAME)
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建文件夹：{e}"))?;
    Ok(dir.to_string_lossy().into_owned())
}

/// 换个地方保存。返回 false 表示用户取消了。不能在主线程调用。
pub fn choose_folder(app: &AppHandle) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    #[cfg(target_os = "macos")]
    crate::panel::come_forward(app); // 从卡片点过来时本应用不在前台，选择窗口会被挡住
    let Some(dir) = app.dialog().file().set_title("选择保存截图和录屏的文件夹").blocking_pick_folder() else { return Ok(false) };
    let dir = dir.into_path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    let shared = app.state::<crate::store::Shared>();
    let mut store = shared.lock().unwrap();
    store.settings.capture_dir = Some(dir);
    store.save()?;
    Ok(true)
}
#[cfg(target_os = "macos")]
fn why(e: std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() { StorageFull | QuotaExceeded => "磁盘空间不足".into(), PermissionDenied | ReadOnlyFilesystem => "这个文件夹不允许写入".into(), NotFound => "保存的文件夹不见了".into(), _ => e.to_string() }
}

pub use imp::*;

const KINDS: [&str; 4] = ["png", "mov", "mp4", "gif"];
/// 是不是截图文件夹里的图片或录像。界面传来的路径都要先过这一关
pub fn is_own(app: &AppHandle, path: &str) -> bool {
    let path = std::path::Path::new(path);
    folder(app).is_ok_and(|d| places(&d).iter().any(|p| path.parent() == Some(p))) && path.is_file()
        && path.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str()))
}
/// 最近的截图和录屏，新的在前：（路径，修改时间的毫秒数）
pub fn recent(dir: &str, text: &str, limit: usize) -> Vec<(String, i64)> {
    let text = text.trim().to_lowercase();
    let mut out: Vec<_> = places(dir).into_iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().filter_map(|e| {
        let path = e.path();
        let (name, ext) = (path.file_stem()?.to_str()?.to_lowercase(), path.extension()?.to_str()?.to_lowercase());
        if name.starts_with('.') || !KINDS.contains(&ext.as_str()) || !text.split_whitespace().all(|w| name.contains(w)) { return None; }
        let at = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
        Some((path.to_string_lossy().into_owned(), at))
    }).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn recent_lists_only_pictures_and_videos_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        for (i, name) in ["截图 1.png", "笔记.txt", "录屏 2.mov", "截图 3.png", ".临时.png"].iter().enumerate() {
            let f = std::fs::File::create(dir.path().join(name)).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(100 + i as u64)).unwrap();
        }
        let names = |text: &str| super::recent(dir.path().to_str().unwrap(), text, 10).into_iter().map(|(p, _)| p.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names(""), ["截图 3.png", "录屏 2.mov", "截图 1.png"]);
        assert_eq!(names("录屏"), ["录屏 2.mov"]);
        assert!(super::recent("/没有这个文件夹", "", 10).is_empty());
    }
}

/// 菜单栏里的“录屏 / 停止录屏”
#[cfg(target_os = "macos")]
pub struct RecordItem(pub tauri::menu::MenuItem<tauri::Wry>);

#[derive(Clone, Copy, PartialEq)]
pub enum Shot {
    /// 选区或窗口，截完打开标注
    Area,
    Full,
    /// 选区，截完直接识别文字
    Text,
}

pub fn file(app: &AppHandle, prefix: &str, ext: &str) -> Result<String, String> {
    let name = format!("{prefix} {}.{ext}", chrono::Local::now().format("%Y-%m-%d %H.%M.%S"));
    Ok(std::path::Path::new(&folder(app)?).join(name).to_string_lossy().into_owned())
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{file, why, Shot};
    use crate::card::{self, Fix};
    use crate::overlay::{self, Hud, Note, Purpose, Stage};
    use crate::record::{Options, Recording};
    use crate::{clipboard, ocr, panel, platform, store::Shared};
    use launcher_core::history::ClipKind;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};

    /// 录屏进行到哪一步。只有 ON 时才有 CURRENT。
    static PHASE: AtomicU8 = AtomicU8::new(IDLE);
    const IDLE: u8 = 0;
    const STARTING: u8 = 1;
    const ON: u8 = 2;
    const SAVING: u8 = 3;
    /// 从“制作 GIF”开始的：录完直接转。换成普通录屏或截图时作废
    static WANT_GIF: AtomicBool = AtomicBool::new(false);
    /// 剩余空间少于这么多就不开始录
    const ROOM: u64 = 300_000_000;
    #[derive(Clone)]
    struct Session { recording: Arc<Recording>, path: String, rect: [i32; 4] }
    static CURRENT: Mutex<Option<Session>> = Mutex::new(None);
    /// 系统提前结束了录制。可能发生在还没准备好的时候，所以单独记下
    static ENDED: AtomicBool = AtomicBool::new(false);

    static STOPPED: Mutex<Option<Instant>> = Mutex::new(None);

    pub fn recording() -> bool { [STARTING, ON].contains(&PHASE.load(SeqCst)) }
    /// （已录毫秒数，是否暂停）
    pub fn progress() -> Option<(i64, bool)> { CURRENT.lock().unwrap().as_ref().map(|s| s.recording.progress()) }

    /// 没有权限时出卡片说明，返回 false。
    fn allowed(app: &AppHandle) -> bool {
        if platform::can_record_screen() { return true; }
        panel::hide(app, true);
        let app = app.clone();
        std::thread::spawn(move || card::trouble(&app, "还没有录屏权限", "截图和录屏都要用到。打开开关后，重新打开 Deft", Fix::Allow));
        false
    }
    /// 不能在主线程调用：等面板真正从屏幕上消失。
    fn clear_panel(app: &AppHandle) {
        panel::hide_and_wait(app);
        overlay::drop_card(app);
        std::thread::sleep(Duration::from_millis(120));
    }

    // ---- 截图：先定格，在定格的画面上选和画，见 overlay.rs 的 region 和 region.ts ----

    /// 不能在主线程调用。
    pub fn shoot(app: &AppHandle, shot: Shot) -> Result<(), String> {
        if overlay::picking() { overlay::leave_picking(app); return Ok(()); } // 再按一次就收起；画过的先问
        if !allowed(app) { return Ok(()); }
        card::remember_app();
        panel::hide(app, true);
        WANT_GIF.store(false, SeqCst); // 截图框好后也能改成录屏
        let whole = if shot == Shot::Full { Some(overlay::screen_rect(app).ok_or("找不到屏幕")?) } else { None };
        overlay::pick(app, if shot == Shot::Text { Purpose::Text } else { Purpose::Shot }, Stage::Pick, whole)
    }
    /// 复制和存文件各自成不成功
    pub struct Kept { pub copied: Result<(), String>, pub path: Result<String, String> }
    pub fn save_shot(app: &AppHandle, png: &[u8]) -> Result<String, String> {
        let path = file(app, "截图", "png")?;
        std::fs::write(&path, png).map_err(why)?;
        Ok(path)
    }
    /// 复制、存一份，并进入剪贴板历史。两样都没成才算失败。
    pub fn keep_shot(app: &AppHandle, png: &[u8]) -> Result<Kept, String> {
        let kept = Kept { copied: clipboard::write_image(png), path: save_shot(app, png) };
        clipboard::remember(app, ClipKind::Image, png, Some(&platform::png_size(png)), Some(clipboard::own("截图")));
        match (&kept.copied, &kept.path) { (Err(a), Err(b)) => Err(format!("{a}；{b}")), _ => Ok(kept) }
    }
    /// 只要文字，不留截图。不能在主线程调用。
    pub fn read_shot(app: &AppHandle, png: &[u8]) {
        card::say(app, match ocr::copy_text(app, png) {
            Ok(text) if text.is_empty() => Note { text: "没有识别到文字".into(), warn: true, ..Default::default() },
            Ok(text) => Note { text: format!("已复制 {} 个字", text.chars().count()), detail: text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect(), ..Default::default() },
            Err(e) => Note { text: e, warn: true, ..Default::default() },
        });
    }

    // ---- 录屏 ----

    /// 录屏快捷键：没在录就选区域，正在选就收起，正在录就停止。
    pub fn record_area(app: &AppHandle) -> Result<(), String> { choose(app, false) }
    /// 和录屏一样选区域、录制，停止后直接转成 GIF。
    pub fn make_gif(app: &AppHandle) -> Result<(), String> { choose(app, true) }
    fn choose(app: &AppHandle, gif: bool) -> Result<(), String> {
        if recording() { stop(app); return Ok(()); }
        // 停止时连按了两下：第二下不能又打开选区，或报“还在保存”
        if STOPPED.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(600)) { return Ok(()); }
        if overlay::picking() { overlay::leave_picking(app); return Ok(()); }
        if !ready(app) { return Ok(()); }
        panel::hide(app, true);
        WANT_GIF.store(gif, SeqCst);
        overlay::pick(app, Purpose::Record, Stage::Pick, None)
    }
    /// 录鼠标所在的那块屏幕，不用再选。
    pub fn record_full(app: &AppHandle) -> Result<(), String> {
        if !ready(app) { return Ok(()); }
        panel::hide(app, true);
        WANT_GIF.store(false, SeqCst);
        let app = app.clone();
        std::thread::spawn(move || if let Some(rect) = overlay::screen_rect(&app) { prepare(&app, rect); });
        Ok(())
    }
    fn ready(app: &AppHandle) -> bool {
        if !allowed(app) { return false; }
        if PHASE.load(SeqCst) != IDLE {
            let app = app.clone();
            std::thread::spawn(move || overlay::note(&app, Note { text: "还在保存上一段，请稍等…".into(), busy: true, ..Default::default() }));
            return false;
        }
        card::remember_app();
        true
    }
    /// 没在录，也没在保存
    pub fn idle() -> bool { PHASE.load(SeqCst) == IDLE }
    /// 区域已经定了：倒数，或者直接开始。
    pub fn prepare(app: &AppHandle, rect: [i32; 4]) {
        let countdown = app.state::<Shared>().lock().unwrap().settings.rec_countdown;
        if !countdown { clear_panel(app); return begin(app, rect); }
        if let Err(e) = overlay::pick(app, Purpose::Record, Stage::Count, Some(rect)) { panel::show_message(app, &e, true); }
    }

    /// 真正开始录。不能在主线程调用。
    pub fn begin(app: &AppHandle, rect: [i32; 4]) {
        if PHASE.compare_exchange(IDLE, STARTING, SeqCst, SeqCst).is_err() { return; }
        ENDED.store(false, SeqCst);
        let start = || {
            let path = file(app, "录屏", "mov").map_err(|e| (e, Fix::RecordPlace(rect)))?;
            let dir = std::path::Path::new(&path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            if platform::free_space(&dir).is_some_and(|b| b < ROOM) { return Err(("磁盘快满了，先腾出一些空间".into(), Fix::Space)); }
            let (sharp, fps, cursor) = {
                let shared = app.state::<Shared>();
                let store = shared.lock().unwrap();
                (store.settings.rec_sharp, store.settings.rec_fps, store.settings.rec_cursor)
            };
            let scale = if sharp { overlay::scale_at(app, rect) } else { 1.0 }; // 要等主线程，不能占着锁
            let handle = app.clone();
            let recording = Recording::start(Options { rect, scale, fps, cursor, path: path.clone() }, move || { ENDED.store(true, SeqCst); stop(&handle); }).map_err(|e| (e, Fix::Record(rect)))?;
            Ok::<_, (String, Fix)>(Session { recording: Arc::new(recording), path, rect })
        };
        match start() {
            Ok(session) => {
                *CURRENT.lock().unwrap() = Some(session);
                PHASE.store(ON, SeqCst);
                show_state(app, Some("● 录屏中"));
                // 显示之前可能已经停了，所以到主线程上再看一眼，免得留下没人收的边框
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || if PHASE.load(SeqCst) == ON {
                    let _ = overlay::pick(&handle, Purpose::Record, Stage::Frame, Some(rect));
                    overlay::show_hud(&handle, Hud::Recording, rect);
                });
                if ENDED.load(SeqCst) { stop(app); }
            }
            Err((e, fix)) => {
                PHASE.store(IDLE, SeqCst);
                clear(app);
                card::trouble(app, "没有开始录屏", &e, fix);
            }
        }
    }
    /// 录制途中截了图，选区窗口被借走，用完再把边框放回来。
    pub fn reframe(app: &AppHandle) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let rect = CURRENT.lock().unwrap().as_ref().map(|s| s.rect);
            if rect.is_some() && !overlay::picking() { let _ = overlay::pick(&handle, Purpose::Record, Stage::Frame, rect); } // 又开了新的选区就先不放
        });
    }
    /// 收起和录屏有关的所有窗口。
    fn clear(app: &AppHandle) {
        overlay::close_frame(app); // 录制中又开了截图的，不能连它一起收掉
        overlay::hide_hud(app);
        show_state(app, None);
    }

    pub fn pause(app: &AppHandle, on: bool) {
        if let Some(s) = CURRENT.lock().unwrap().as_ref() { if on { s.recording.pause() } else { s.recording.resume() } }
        overlay::refresh_hud(app);
    }
    pub fn stop(app: &AppHandle) {
        ENDED.store(true, SeqCst); // 还在启动时按停止：记下来，一启动好就停
        finish(app, After::Save);
    }
    pub fn discard(app: &AppHandle) { finish(app, After::Discard); }
    pub fn restart(app: &AppHandle) { finish(app, After::Restart); }

    #[derive(Clone, Copy, PartialEq)]
    enum After { Save, Discard, Restart }
    fn finish(app: &AppHandle, after: After) {
        // 重复按停止时只有第一次有效
        if PHASE.compare_exchange(ON, SAVING, SeqCst, SeqCst).is_err() { return; }
        let Some(Session { recording, path, rect }) = CURRENT.lock().unwrap().take() else { return };
        *STOPPED.lock().unwrap() = Some(Instant::now());
        clear(app); // 先收起窗口：保存要等一会儿，不能让人以为还在录
        let app = app.clone();
        std::thread::spawn(move || {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || { let _ = tx.send(recording.finish(after == After::Save)); });
            // 很快就能存好时什么都不说，免得闪一下
            let result = rx.recv_timeout(Duration::from_millis(500)).or_else(|_| {
                if after == After::Save { overlay::note(&app, Note { text: "正在保存录像…".into(), busy: true, ..Default::default() }); }
                rx.recv()
            }).unwrap_or_else(|_| Err("保存时出错".into()));
            PHASE.store(IDLE, SeqCst);
            match (after, result) {
                (After::Restart, _) => prepare(&app, rect),
                (After::Discard, _) => {}
                (_, result) => {
                    // 没有正常存完的，每隔几秒也落过盘，能播放就照样留下
                    let (seconds, cut) = match result {
                        Ok(seconds) => (seconds, None),
                        Err(e) => (crate::record::length(&path), Some(if platform::free_space(&path).is_some_and(|b| b < ROOM) { "磁盘空间不足，后面的没有录上".to_string() } else { e })),
                    };
                    if let Some(e) = cut.as_ref().filter(|_| seconds < 0.5) {
                        let short = e == "没有录到画面";
                        wait_picking();
                        overlay::hide_hud(&app);
                        return card::trouble(&app, if short { "录得太短，没有录到画面" } else { "录屏没有保存成功" }, if short { "开始后多等一会儿再停" } else { e }, Fix::Record(rect));
                    }
                    let copied = clipboard::write_files(vec![path.clone()]);
                    clipboard::remember(&app, ClipKind::File, path.as_bytes(), None, Some(clipboard::own("录屏")));
                    wait_picking();
                    if PHASE.load(SeqCst) != IDLE { return; } // 又录上了
                    // 太长的、没录完整的先出录像卡片，转不转由用户决定
                    if WANT_GIF.swap(false, SeqCst) && cut.is_none() && seconds <= card::GIF_EASY && card::to_gif(&app, path.clone(), seconds).is_ok() { return; }
                    card::movie(&app, path, seconds, copied, cut, rect);
                }
            }
        });
    }
    /// 又在选区了：等选完再出卡片，免得盖住或被截进去。
    pub fn wait_picking() { for _ in 0..6000 { if !overlay::picking() { return; } std::thread::sleep(Duration::from_millis(100)); } }
    /// 退出应用时把正在录的存好。会等文件写完，最多几秒。
    pub fn quit() {
        overlay::flush_trash();
        let Some(s) = CURRENT.lock().unwrap().take() else {
            // 已经按了停止，正在写文件
            for _ in 0..160 { if PHASE.load(SeqCst) != SAVING { break; } std::thread::sleep(Duration::from_millis(50)); }
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(s.recording.finish(true)); });
        let _ = rx.recv_timeout(Duration::from_secs(8));
    }

    /// 菜单栏图标旁的文字，和菜单里的“录屏 / 停止录屏”。
    fn show_state(app: &AppHandle, text: Option<&str>) {
        if let Some(tray) = app.tray_by_id("main") { let _ = tray.set_title(text); }
        let _ = app.state::<super::RecordItem>().0.set_text(if text.is_some() { "停止录屏" } else { "录屏" });
    }
}

#[cfg(windows)]
mod imp {
    use super::Shot;
    use crate::{panel, platform};
    use tauri::AppHandle;

    pub fn recording() -> bool { false } // 由系统截图工具自己控制
    pub fn stop(_: &AppHandle) {}
    pub fn quit() {}

    /// 等同于按 Win+Shift+S。结果进入剪贴板，由监听记录到历史。
    pub fn shoot(app: &AppHandle, _shot: Shot) -> Result<(), String> {
        panel::hide_and_wait(app);
        platform::press_snipping_keys()
    }
    pub fn record_area(app: &AppHandle) -> Result<(), String> {
        panel::hide(app, false);
        tauri_plugin_opener::open_url("ms-screenclip://capture/video?user-agent=ProTool", None::<&str>)
            .map_err(|e| format!("无法打开系统截图工具：{e}"))
    }
    pub fn record_full(app: &AppHandle) -> Result<(), String> { record_area(app) }
}

#[cfg(test)]
mod name_tests {
    #[test]
    fn files_saved_before_the_rename_are_still_found() {
        let root = std::env::temp_dir().join(format!("rename-test-{}", std::process::id()));
        let (new, old) = (root.join(super::NAME), root.join(super::OLD_NAMES[0]));
        std::fs::create_dir_all(&new).unwrap();
        for n in super::OLD_NAMES {
            std::fs::create_dir_all(root.join(n)).unwrap();
            std::fs::write(root.join(n).join(format!("旧 {n}.png")), "x").unwrap();
        }
        std::fs::write(new.join("新.mov"), "x").unwrap();
        assert_eq!(super::recent(new.to_str().unwrap(), "", 9).len(), 3);
        assert_eq!(super::recent(old.to_str().unwrap(), "", 9).len(), 1); // 另选的文件夹只看它自己
        std::fs::remove_dir_all(root).unwrap();
    }
}
