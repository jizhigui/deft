//! 扫描已安装的应用。
use launcher_core::search::{Item, Kind};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// 唤起面板时更新：哪些应用在运行，以及有没有新装或卸载的应用（最多每分钟扫一次）。
/// 看哪些应用在运行，用来显示“退出、重启”。要几十毫秒，所以等面板显示之后再查，有变化才通知界面。
pub fn refresh_running(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    std::thread::spawn(move || {
        let now = crate::platform::running_paths();
        let shared = app.state::<crate::store::Shared>();
        let changed = std::mem::replace(&mut shared.lock().unwrap().running, now.clone()) != now;
        if changed { let _ = app.emit("running-changed", ()); }
    });
}

pub fn refresh(app: &tauri::AppHandle) {
    use tauri::Manager;
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if crate::diag::selftest() { return; }
    {
        let mut last = LAST.lock().unwrap();
        if last.is_some_and(|t| t.elapsed().as_secs() < 60) { return; }
        *last = Some(std::time::Instant::now());
    }
    let apps = scan();
    if !apps.is_empty() { app.state::<crate::store::Shared>().lock().unwrap().apps = apps; }
}

pub fn scan() -> Vec<Item> {
    let mut found = Vec::new();
    for root in roots() { walk(&root, 0, &mut found); }
    if cfg!(target_os = "macos") { found.push(PathBuf::from("/System/Library/CoreServices/Finder.app")); } // 访达不在常规的应用目录里
    let mut seen = HashSet::new();
    let mut items: Vec<Item> = found.into_iter()
        .filter_map(|path| {
            let file_name = path.file_stem()?.to_string_lossy().into_owned();
            let title = display_name(&path).unwrap_or_else(|| file_name.clone());
            // Windows 的“所有用户”和“当前用户”开始菜单里常有同名快捷方式
            if cfg!(windows) && !seen.insert(title.to_lowercase()) { return None; }
            let path = path.to_string_lossy().into_owned();
            Some(Item::new(path.clone(), Kind::App, title, path, Some(&file_name)))
        })
        .collect();
    items.sort_by_key(|i| i.title.to_lowercase());
    items
}

fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT)) { out.push(path); }
        else if depth < 3 && path.is_dir() { walk(&path, depth + 1, out); }
    }
}

#[cfg(target_os = "macos")]
const EXT: &str = "app";
#[cfg(windows)]
const EXT: &str = "lnk";

#[cfg(target_os = "macos")]
fn roots() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications"), PathBuf::from("/System/Applications")];
    if let Some(home) = std::env::var_os("HOME") { dirs.push(PathBuf::from(home).join("Applications")); }
    dirs
}

/// 开始菜单快捷方式。验证版不含只在商店安装的应用。
#[cfg(windows)]
fn roots() -> Vec<PathBuf> {
    ["ProgramData", "APPDATA"].iter().filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs")).collect()
}

#[cfg(target_os = "macos")]
fn display_name(path: &Path) -> Option<String> {
    use objc2_foundation::{NSFileManager, NSString};
    let name = NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(path.to_str()?)).to_string();
    Some(name.strip_suffix(".app").unwrap_or(&name).to_string())
}
#[cfg(windows)]
fn display_name(_: &Path) -> Option<String> { None }
