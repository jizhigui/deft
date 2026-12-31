//! 面板的显示与焦点，两端各一份实现。
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Copy, PartialEq)]
pub enum Mode { All, Clip, File, Snippet, Shots }
impl Mode {
    pub const fn name(self) -> &'static str { match self { Self::All => "all", Self::Clip => "clip", Self::File => "file", Self::Snippet => "snip", Self::Shots => "shot" } }
    pub fn parse(name: &str) -> Self { [Self::Clip, Self::File, Self::Snippet, Self::Shots].into_iter().find(|m| m.name() == name).unwrap_or(Self::All) }
}

static PINNED: AtomicBool = AtomicBool::new(false);
static MODE: AtomicU8 = AtomicU8::new(0);
/// 点了别处而收起的时刻。不久后再打开，刚才输入的还在
static LEFT: Mutex<Option<Instant>> = Mutex::new(None);
/// 主动收起的时刻。收起时系统也会报一次失焦，不能算误关
static CLOSED: Mutex<Option<Instant>> = Mutex::new(None);
fn closing() { *LEFT.lock().unwrap() = None; *CLOSED.lock().unwrap() = Some(Instant::now()); }
const COME_BACK: Duration = Duration::from_secs(60);
/// 刚才是不是误收起的；wanted 是这次要打开的列表，主面板算“接着刚才的”
fn returning(left: Option<Duration>, last: Mode, wanted: Mode) -> bool { left.is_some_and(|t| t < COME_BACK) && (wanted == Mode::All || wanted == last) }

pub fn set_pinned(on: bool) { PINNED.store(on, Relaxed) }
pub fn is_pinned() -> bool { PINNED.load(Relaxed) }
/// 界面里切换列表时同步过来，热键据此判断是收起还是切换
pub fn set_mode(mode: Mode) { MODE.store(mode as u8, Relaxed) }
pub fn mode() -> Mode { [Mode::All, Mode::Clip, Mode::File, Mode::Snippet, Mode::Shots][MODE.load(Relaxed) as usize] }
pub use imp::{put_away, setup, show_panel};
#[cfg(target_os = "macos")]
pub use imp::{come_forward, fit_shadow, into_panel, show_quietly};

fn on_main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || f(&handle));
}

fn visible(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false))
}

pub fn toggle(app: &AppHandle, mode: Mode) {
    if visible(app) && MODE.load(Relaxed) == mode as u8 { hide(app, true) } else { show(app, mode) }
}

pub fn show(app: &AppHandle, mode: Mode) {
    let back = !visible(app) && returning(LEFT.lock().unwrap().take().map(|t| t.elapsed()), self::mode(), mode);
    open(app, if back { self::mode() } else { mode }, back);
}
/// keep：保留上次输入的内容
fn open(app: &AppHandle, mode: Mode, keep: bool) {
    app.state::<crate::diag::Diag>().pressed();
    #[cfg(target_os = "macos")]
    if !crate::overlay::leave_picking(app) { return; } // 选区盖着整块屏幕，不收起的话面板会被压在下面。画过的先问，这次不打开
    set_mode(mode);
    on_main(app, move |app| {
        if !visible(app) {
            place(app);
            imp::show(app);
        }
        // 界面收到后清空并聚焦搜索框
        let _ = app.emit("panel-shown", (mode.name(), keep));
    });
    let app = app.clone();
    std::thread::spawn(move || { crate::apps::refresh(&app); crate::files::refresh(&app); });
}

/// 放在鼠标所在屏幕的中间偏上：多块屏幕时，不会跑到没在看的那块上。
fn place(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let spot = || -> Result<(f64, f64), Box<dyn std::error::Error>> {
        let ([x, y, w, h], _) = crate::overlay::screen(app)?;
        let size = window.outer_size()?.to_logical::<f64>(window.scale_factor()?);
        Ok((x + (w - size.width) / 2.0, y + ((h - size.height) * 0.38).max(0.0)))
    };
    match spot() {
        Ok((x, y)) => { let _ = window.set_position(tauri::LogicalPosition::new(x, y)); }
        _ => { let _ = window.center(); }
    }
}

/// 打开面板显示一句话：热键触发的操作失败，或识别文字完成时用。
pub fn show_message(app: &AppHandle, text: &str, error: bool) {
    *LEFT.lock().unwrap() = None;
    let (app, text) = (app.clone(), text.to_string());
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        for _ in 0..6000 { if !crate::overlay::marking() { break; } std::thread::sleep(Duration::from_millis(100)); } // 正在标注，等画完再说
        open(&app, if error { Mode::All } else { Mode::Clip }, false);
        std::thread::sleep(Duration::from_millis(200)); // 等界面重置完
        let _ = app.emit("panel-message", (text, error));
    });
}

/// 面板收起后不能再撤销，删掉的内容也不留在内存里。另开线程：调用者可能正占着锁。
fn forget(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || app.state::<crate::store::Shared>().lock().unwrap().deleted = None);
}

/// restore：把焦点还给原窗口（只对 Windows 有意义）
pub fn hide(app: &AppHandle, restore: bool) {
    closing();
    forget(app);
    on_main(app, move |app| if visible(app) { imp::hide(app, restore) });
}

/// 收起并等它真正执行完，供粘贴和截图前使用。不能在主线程调用。
pub fn hide_and_wait(app: &AppHandle) {
    closing();
    forget(app);
    let (tx, rx) = channel();
    on_main(app, move |app| { if visible(app) { imp::hide(app, true); } let _ = tx.send(()); });
    let _ = rx.recv_timeout(Duration::from_secs(1));
}

/// 用户点了别的窗口。此时只隐藏，不能抢回焦点。
pub fn on_blur(app: &AppHandle) {
    if !visible(app) { return; }
    if crate::diag::selftest() {
        app.state::<crate::diag::Diag>().disturbed.fetch_add(1, Relaxed);
    } else if !is_pinned() && !crate::dragout::dragging() {
        let slip = CLOSED.lock().unwrap().is_none_or(|t| t.elapsed() > Duration::from_millis(500));
        hide(app, false);
        if slip { *LEFT.lock().unwrap() = Some(Instant::now()); }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use tauri::{AppHandle, Manager, WebviewWindow};
    use tauri_nspanel::{tauri_panel, CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt};

    tauri_panel! {
        panel!(LauncherPanel {
            config: { can_become_key_window: true, is_floating_panel: true }
        })
        // 控制条和完成卡片：点它也不拿走键盘，用户可以接着打字
        panel!(QuietPanel {
            config: { can_become_key_window: false, is_floating_panel: true }
        })
    }

    /// 把普通窗口转成不激活应用的面板。cover：盖住菜单栏。
    pub fn into_panel(window: &WebviewWindow, cover: bool) -> Result<(), Box<dyn std::error::Error>> {
        let panel = if window.label() == "hud" { window.to_panel::<QuietPanel>()? } else { window.to_panel::<LauncherPanel>()? };
        panel.set_level(if cover { PanelLevel::ScreenSaver } else { PanelLevel::Floating }.value());
        panel.add_style_mask(StyleMask::empty().nonactivating_panel().into())?;
        panel.set_collection_behavior(CollectionBehavior::new().full_screen_auxiliary().can_join_all_spaces().into());
        Ok(())
    }
    /// 让本应用来到前台，系统的选择窗口才不会被挡住。
    pub fn come_forward(app: &AppHandle) {
        super::on_main(app, |_| if let Some(m) = objc2::MainThreadMarker::new() {
            #[allow(deprecated)]
            objc2_app_kit::NSApplication::sharedApplication(m).activateIgnoringOtherApps(true);
        });
    }
    pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
        into_panel(&app.get_webview_window("main").ok_or("缺少 main 窗口")?, false)
    }
    /// 系统按第一次显示时的内容算阴影，那时网页还没画出圆角，所以画好后重算一次。
    pub fn fit_shadow(app: &AppHandle) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| super::on_main(app, |app| {
            if let Ok(panel) = app.get_webview_panel("main") { panel.as_panel().invalidateShadow(); }
        }));
    }
    pub fn show_panel(app: &AppHandle, label: &str) {
        let Ok(panel) = app.get_webview_panel(label) else { return };
        panel.show_and_make_key();
        // show_and_make_key 把键盘交给了网页外面的那层视图，它不理会按键。平时窗口得到焦点时 Tauri 会再转给网页，
        // 但窗口本来就有焦点时（选区换到另一块屏幕）没有这一步，Esc 等按键就全都没反应，所以每次都自己转过去。
        if let Some(window) = app.get_webview_window(label) { let _ = AsRef::<tauri::Webview>::as_ref(&window).set_focus(); }
    }
    /// 显示但不接收键盘，用户可以继续打字。
    pub fn show_quietly(app: &AppHandle, label: &str) {
        if let Ok(panel) = app.get_webview_panel(label) { panel.as_panel().orderFrontRegardless(); }
    }
    /// 面板用完只隐藏，留着下次用，绝不关闭，也不还原成普通窗口。
    /// 窗口接收过键盘后，AppKit 会给它换上带观察者的子类：这时再改它的类（to_window）或销毁它，
    /// AppKit 移除观察者时会抛异常，整个程序随之崩溃。
    pub fn put_away(app: &AppHandle, label: &str) {
        if let Ok(panel) = app.get_webview_panel(label) { panel.hide(); }
    }
    pub fn show(app: &AppHandle) {
        // 界面自测只看画面，不接收键盘，免得用户打的字落进来
        if crate::diag::ui_test() { if let Ok(panel) = app.get_webview_panel("main") { panel.as_panel().orderFrontRegardless(); } return; }
        show_panel(app, "main")
    }
    pub fn hide(app: &AppHandle, _restore: bool) {
        if let Ok(panel) = app.get_webview_panel("main") { panel.hide(); }
    }
}

#[cfg(windows)]
mod imp {
    use tauri::{AppHandle, Manager};
    pub fn setup(_: &AppHandle) -> Result<(), Box<dyn std::error::Error>> { Ok(()) }
    pub fn show_panel(app: &AppHandle, label: &str) {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
    pub fn put_away(app: &AppHandle, label: &str) {
        if let Some(w) = app.get_webview_window(label) { let _ = w.hide(); }
    }
    pub fn show(app: &AppHandle) {
        crate::platform::remember_foreground(); // 先记住原窗口，再抢前台
        show_panel(app, "main");
    }
    pub fn hide(app: &AppHandle, restore: bool) {
        // 趁自己还是前台窗口时归还，系统才允许
        if restore { crate::platform::restore_foreground(); }
        if let Some(w) = app.get_webview_window("main") { let _ = w.hide(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_only_after_a_recent_slip() {
        let secs = |n| Some(Duration::from_secs(n));
        assert!(returning(secs(5), Mode::Clip, Mode::Clip));
        assert!(returning(secs(5), Mode::Clip, Mode::All)); // 用主快捷键打开，接着刚才的列表
        assert!(!returning(secs(5), Mode::Clip, Mode::File)); // 明确要去别的列表
        assert!(!returning(secs(61), Mode::All, Mode::All));
        assert!(!returning(None, Mode::All, Mode::All)); // 按 Esc 或执行后收起的
    }
}
