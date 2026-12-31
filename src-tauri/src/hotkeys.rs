//! 全局热键：默认值、用户修改、注册。
use crate::panel::{self, Mode};
use crate::store::Shared;
use crate::{capture, diag};
use serde::Serialize;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// （用途，说明，默认键）。键名用浏览器的 KeyboardEvent.code，空串表示不用热键。
/// macOS 的默认值特意避开 HapiGo（⌥Space、⇧⌘C、⌥E）；
/// Windows 上 Alt+Shift 会切换输入法，所以不用同一套。
#[cfg(target_os = "macos")]
const KEYS: &[(&str, &str, &str)] = &[
    ("panel", "打开主面板", "Alt+Shift+Space"),
    ("clips", "剪贴板历史", "Alt+Shift+KeyC"),
    ("shot", "截图并标注", "Alt+Shift+KeyS"),
    ("record", "选区录屏 / 停止", "Alt+Shift+KeyR"),
    ("text", "识别屏幕文字", ""),
    ("files", "搜索文件", ""),
];
#[cfg(windows)]
const KEYS: &[(&str, &str, &str)] = &[
    ("panel", "打开主面板", "Alt+Space"),
    ("clips", "剪贴板历史", "Alt+KeyC"),
    ("shot", "截图并标注", "Alt+KeyE"),
    ("record", "录屏", "Ctrl+Alt+KeyR"),
    ("files", "搜索文件", ""),
];

/// 实际注册成功的（用途，键）
static ACTIVE: Mutex<Vec<(&str, String)>> = Mutex::new(Vec::new());

#[derive(Serialize)]
pub struct Info { name: &'static str, title: &'static str, label: String, default_label: String, active: bool }

/// "Alt+Shift+KeyC" → macOS “⌥⇧C”，Windows “Alt+Shift+C”。
fn pretty(keys: &str) -> String {
    let mut parts: Vec<&str> = keys.split('+').filter(|p| !p.is_empty()).collect();
    let Some(code) = parts.pop() else { return String::new() };
    let key = match code {
        "ArrowUp" => "↑", "ArrowDown" => "↓", "ArrowLeft" => "←", "ArrowRight" => "→",
        "Comma" => ",", "Period" => ".", "Slash" => "/", "Semicolon" => ";", "Quote" => "'", "Backquote" => "`",
        "Minus" => "-", "Equal" => "=", "BracketLeft" => "[", "BracketRight" => "]", "Backslash" => "\\",
        _ => code.strip_prefix("Key").or(code.strip_prefix("Digit")).unwrap_or(code),
    };
    if cfg!(target_os = "macos") {
        let symbols: String = [("Ctrl", '⌃'), ("Alt", '⌥'), ("Shift", '⇧'), ("Super", '⌘')].iter()
            .filter(|(name, _)| parts.contains(name)).map(|(_, s)| *s).collect();
        symbols + key
    } else {
        parts.iter().map(|p| if *p == "Super" { "Win" } else { p }).chain([key]).collect::<Vec<_>>().join("+")
    }
}

/// 用户设置的键，没改过就是默认值。
fn wanted(app: &AppHandle, name: &str) -> String {
    let default = KEYS.iter().find(|k| k.0 == name).map_or("", |k| k.2);
    app.state::<Shared>().lock().unwrap().settings.hotkeys.get(name).cloned().unwrap_or_else(|| default.into())
}

/// 已注册的热键文字；没注册上时为空。
pub fn label(name: &str) -> String {
    ACTIVE.lock().unwrap().iter().find(|(n, _)| *n == name).map(|(_, keys)| pretty(keys)).unwrap_or_default()
}

pub fn report() -> String {
    KEYS.iter().map(|(name, ..)| { let l = label(name); format!("{name}={}", if l.is_empty() { "未启用" } else { &l }) })
        .collect::<Vec<_>>().join("  ")
}

pub fn list(app: &AppHandle) -> Vec<Info> {
    KEYS.iter().map(|&(name, title, default)| Info {
        name, title, label: pretty(&wanted(app, name)), default_label: pretty(default), active: !label(name).is_empty(),
    }).collect()
}

/// macOS 不会告诉我们组合键是否已被别的应用使用，注册“成功”也可能抢不到。
fn bind(app: &AppHandle, name: &'static str, keys: &str) -> Result<(), String> {
    app.global_shortcut().on_shortcut(keys, move |app, _, event| {
        if event.state() == ShortcutState::Pressed { pressed(app, name); }
    }).map_err(|_| format!("{} 用不了，可能已被占用，请换一个", pretty(keys)))?;
    ACTIVE.lock().unwrap().push((name, keys.into()));
    Ok(())
}

pub fn register_all(app: &AppHandle) {
    for &(name, ..) in KEYS {
        let keys = wanted(app, name);
        if keys.is_empty() || !label(name).is_empty() { continue; }
        if let Err(e) = bind(app, name, &keys) { eprintln!("{e}"); }
    }
}

/// 录入新热键时先全部停用，否则按下旧键会触发动作。
pub fn pause(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    ACTIVE.lock().unwrap().clear();
}

fn check(keys: &str) -> Result<Shortcut, String> {
    let shortcut: Shortcut = keys.parse().map_err(|_| "不支持这个按键，请换一个".to_string())?;
    let parts: Vec<&str> = keys.split('+').collect();
    let (code, mods) = parts.split_last().ok_or("请按下组合键")?;
    let function_key = code.len() > 1 && code.starts_with('F') && code[1..].chars().all(|c| c.is_ascii_digit());
    // 只有 Shift 的组合会挡住正常打字
    if !function_key && !mods.iter().any(|m| ["Ctrl", "Alt", "Super"].contains(m)) {
        return Err(format!("请至少加上 {} 中的一个", if cfg!(target_os = "macos") { "⌃ ⌥ ⌘" } else { "Ctrl、Alt" }));
    }
    Ok(shortcut)
}

/// keys：Some 为新键（空串表示停用），None 为恢复默认。失败时保留原来的键。
pub fn set(app: &AppHandle, name: &str, keys: Option<String>) -> Result<(), String> {
    let (name, _, default) = *KEYS.iter().find(|k| k.0 == name).ok_or("未知热键")?;
    let new = keys.clone().unwrap_or_else(|| default.into());
    let result = (|| {
        if !new.is_empty() {
            let shortcut = check(&new)?;
            for &(other, title, _) in KEYS {
                if other != name && wanted(app, other).parse::<Shortcut>().is_ok_and(|s| s == shortcut) {
                    return Err(format!("{} 已经用于“{title}”", pretty(&new)));
                }
            }
        }
        pause(app);
        if !new.is_empty() { bind(app, name, &new)?; }
        let shared = app.state::<Shared>();
        let mut store = shared.lock().unwrap();
        match keys {
            Some(keys) => store.settings.hotkeys.insert(name.into(), keys),
            None => store.settings.hotkeys.remove(name),
        };
        store.save()
    })();
    register_all(app);
    result
}

/// 按下热键，或点菜单栏里同名的一项。
pub fn pressed(app: &AppHandle, name: &str) {
    if diag::selftest() {
        app.state::<diag::Diag>().hotkey_hits.fetch_add(1, Relaxed);
        return;
    }
    let result = match name {
        "panel" => { panel::toggle(app, Mode::All); Ok(()) }
        "clips" => { panel::toggle(app, Mode::Clip); Ok(()) }
        "files" => { panel::toggle(app, Mode::File); Ok(()) }
        // 截图前要等面板收起，不能占用主线程
        "shot" | "text" => {
            let app = app.clone();
            let shot = if name == "text" { capture::Shot::Text } else { capture::Shot::Area };
            std::thread::spawn(move || if let Err(e) = capture::shoot(&app, shot) { panel::show_message(&app, &e, true); });
            Ok(())
        }
        _ => capture::record_area(app),
    };
    if let Err(e) = result { panel::show_message(app, &e, true); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_distinct() {
        let all: Vec<Shortcut> = KEYS.iter().filter(|k| !k.2.is_empty()).map(|k| check(k.2).unwrap()).collect();
        for (i, a) in all.iter().enumerate() { assert!(!all[i + 1..].contains(a)); }
    }

    #[test]
    fn rejects_keys_that_block_typing() {
        assert!(check("KeyA").is_err());
        assert!(check("Shift+KeyA").is_err());
        assert!(check("Alt+Nope").is_err());
        assert!(check("Ctrl+Digit1").is_ok());
        assert!(check("F5").is_ok());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn pretty_uses_symbols() {
        assert_eq!(pretty("Alt+Shift+KeyC"), "⌥⇧C");
        assert_eq!(pretty("Super+Digit1"), "⌘1");
        assert_eq!(pretty(""), "");
    }
}
