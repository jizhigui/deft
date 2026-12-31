//! 文件搜索：什么时候扫描、监听变化。索引本身在 launcher_core::files。
use crate::store::Shared;
use launcher_core::files::{scan, Index};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

const LIMIT: usize = 100_000;
/// 上次扫描后文件有变动
static DIRTY: AtomicBool = AtomicBool::new(false);
static SCANNING: AtomicBool = AtomicBool::new(false);
static WATCHER: Mutex<Option<RecommendedWatcher>> = Mutex::new(None);

pub fn scanning() -> bool { SCANNING.load(SeqCst) }

/// 默认范围：桌面、文稿、下载。
pub fn default_dirs(app: &AppHandle) -> Vec<String> {
    let p = app.path();
    [p.desktop_dir(), p.document_dir(), p.download_dir()].into_iter().flatten().map(|d| d.to_string_lossy().into_owned()).collect()
}

fn roots(app: &AppHandle) -> Vec<PathBuf> {
    app.state::<Shared>().lock().unwrap().settings.file_dirs.iter().flatten().map(PathBuf::from).collect()
}

/// 启动时、改了范围之后调用。没启用时清空索引并停止监听。
pub fn restart(app: &AppHandle) {
    let roots = roots(app);
    *WATCHER.lock().unwrap() = None;
    if roots.is_empty() {
        app.state::<Shared>().lock().unwrap().files = Index::default();
        let _ = app.emit("files-changed", ());
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // 先监听再扫描，扫描期间的变动才不会漏
        let watcher = notify::recommended_watcher(|e: notify::Result<notify::Event>| {
            if e.is_ok_and(|e| !e.kind.is_access()) { DIRTY.store(true, SeqCst); }
        });
        if let Ok(mut watcher) = watcher {
            for root in &roots { let _ = watcher.watch(root, RecursiveMode::Recursive); }
            *WATCHER.lock().unwrap() = Some(watcher);
        }
        rescan(&app);
    });
}

/// 唤起面板时调用：有变动才重新扫描，平时不占资源。
pub fn refresh(app: &AppHandle) { if DIRTY.load(SeqCst) { rescan(app); } }

fn rescan(app: &AppHandle) {
    if SCANNING.swap(true, SeqCst) { DIRTY.store(true, SeqCst); return; }
    loop {
        DIRTY.store(false, SeqCst);
        let before = roots(app);
        let index = scan(&before, LIMIT);
        // 扫描期间用户可能改了范围，旧结果作废
        if roots(app) == before { app.state::<Shared>().lock().unwrap().files = index; break; }
    }
    SCANNING.store(false, SeqCst);
    let _ = app.emit("files-changed", ());
}
