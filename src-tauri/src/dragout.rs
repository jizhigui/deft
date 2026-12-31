//! 从列表、完成卡片、贴图把文件拖到别的应用。用系统自己的文件拖拽，对方收到的是真正的文件。
use crate::store::Shared;
use crate::{capture, overlay, panel, platform};
use launcher_core::history::ClipKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};

/// 拖的时候鼠标在别的应用里，面板不能当成失焦而收起
static DRAGGING: AtomicBool = AtomicBool::new(false);
pub fn dragging() -> bool { DRAGGING.load(SeqCst) }

/// 历史和贴图里的图片没有文件，拖的时候临时写一份。对方可能过一会儿才读，所以晚些再删
fn folder() -> PathBuf { std::env::temp_dir().join(if crate::diag::isolated() { "protool-drag-test" } else { "protool-drag" }) }
pub fn clean() { let _ = std::fs::remove_dir_all(folder()); }
fn as_file(png: &[u8]) -> Result<PathBuf, String> {
    let dir = folder().join(chrono::Local::now().format("%H%M%S%3f").to_string());
    let path = dir.join(format!("图片 {}.png", chrono::Local::now().format("%Y-%m-%d %H.%M.%S")));
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, png)).map_err(|e| format!("无法准备图片：{e}"))?;
    std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(600)); let _ = std::fs::remove_dir_all(dir); });
    Ok(path)
}

/// 界面只能说拖哪一项，不能传任意路径进来。
fn files(app: &AppHandle, window: &WebviewWindow, id: &str) -> Result<Vec<PathBuf>, String> {
    let gone = "文件已被移走或删除";
    let shared = app.state::<Shared>();
    let found = match id.split_once(':') {
        Some(("clip", n)) => {
            let n: i64 = n.parse().map_err(|_| "记录编号无效")?;
            let store = shared.lock().unwrap();
            let kind = store.clips.iter().find(|c| c.entry.id == n).ok_or("该记录已不存在")?.entry.kind;
            let body = store.history.as_ref().ok_or("剪贴板历史未打开")?.body(n).map_err(|e| e.to_string())?;
            drop(store);
            match kind {
                ClipKind::Image => vec![as_file(&body)?],
                ClipKind::File => String::from_utf8_lossy(&body).lines().map(PathBuf::from).collect(),
                ClipKind::Text => return Err("文字不能拖出".into()),
            }
        }
        Some(("file", path)) if shared.lock().unwrap().files.find(path).is_some() => vec![path.into()],
        Some(("shot", path)) if capture::is_own(app, path) => vec![path.into()],
        _ if id == "pin" => vec![as_file(&overlay::image_of(app, window.label()).ok_or("图片已经不在了")?)?],
        #[cfg(target_os = "macos")]
        _ if id == "hud" => {
            let done = overlay::card_done().ok_or(gone)?;
            vec![match (done.file(), done.image()) { (Some(path), _) => path.into(), (_, Some(png)) => as_file(png)?, _ => return Err(gone.into()) }]
        }
        _ => return Err("这一项不能拖出".into()),
    };
    let found: Vec<_> = found.into_iter().filter(|p| p.exists()).collect();
    if found.is_empty() { Err(gone.into()) } else { Ok(found) }
}

/// 拖动时跟着鼠标的小图。不能为它多等：手已经在动了
fn small(path: &str) -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let path = path.to_string();
    std::thread::spawn(move || { let _ = tx.send(platform::thumbnail(&path, 160.0)); });
    rx.recv_timeout(Duration::from_millis(200)).ok().flatten()
}
/// 松手的地方还在自己的窗口里
fn over(window: &WebviewWindow, at: (f64, f64)) -> bool {
    #[cfg(target_os = "macos")]
    let (at, k) = (platform::mouse().unwrap_or(at), window.scale_factor().unwrap_or(1.0));
    #[cfg(windows)]
    let k = 1.0;
    let (Ok(p), Ok(s)) = (window.outer_position(), window.outer_size()) else { return false };
    let (p, s) = (p.to_logical::<f64>(k), s.to_logical::<f64>(k));
    at.0 >= p.x && at.1 >= p.y && at.0 < p.x + s.width && at.1 < p.y + s.height
}

#[tauri::command(async)]
pub fn drag_out(app: AppHandle, window: WebviewWindow, id: String) -> Result<(), String> {
    let files = files(&app, &window, &id)?;
    let first = files[0].to_string_lossy().into_owned();
    let picture = Path::new(&first).extension().is_some_and(|e| ["png", "jpg", "jpeg", "gif", "mov", "mp4"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let image = Some(picture).filter(|p| *p).and_then(|_| small(&first)).or_else(|| platform::icon_png(&first, 64.0))
        .unwrap_or_else(|| include_bytes!("../icons/32x32.png").to_vec());
    if !platform::button_down() { return Ok(()); } // 准备好之前就松手了，算没拖
    DRAGGING.store(true, SeqCst);
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        let (after, label) = (handle.clone(), window.label().to_string());
        if !platform::button_down() { DRAGGING.store(false, SeqCst); return; }
        let own = window.clone();
        let started = drag::start_drag(&window, drag::DragItem::Files(files), drag::Image::Raw(image), move |result, at| {
            DRAGGING.store(false, SeqCst);
            if !matches!(result, drag::DragResult::Dropped) || over(&own, (at.x as f64, at.y as f64)) { return; } // 又放回自己身上，是反悔了
            // 放下就是用完了：收起来源，不用再按 Esc
            if label == "main" { if !panel::is_pinned() { panel::hide(&after, false); } }
            #[cfg(target_os = "macos")]
            if label == "hud" { overlay::hide_hud(&after); }
        }, drag::Options::default());
        if let Err(e) = started { DRAGGING.store(false, SeqCst); eprintln!("无法拖出：{e}"); }
    });
    if result.is_err() { DRAGGING.store(false, SeqCst); }
    result.map_err(|e| e.to_string())
}
