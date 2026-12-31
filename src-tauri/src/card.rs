//! 截图、录屏完成后，屏幕角落的那张卡片：先说结果，再给常用的几个选项。截图还有一键粘贴，录屏只复制。
//! 两种共用。不抢键盘，不理它也不影响：内容早已复制好。窗口本身见 overlay.rs 的 hud。
use crate::overlay::{self, Hud, Note};
use crate::store::Shared;
use crate::{capture, clipboard, panel, platform};
use platform::Front;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// 截图、录屏前正在用的应用。粘贴按钮写的就是它
static BEFORE: Mutex<Option<Front>> = Mutex::new(None);
pub fn remember_app() { *BEFORE.lock().unwrap() = platform::front_app(); }
/// 连着截了几张，和上一张的时刻
static RUN: Mutex<(usize, Option<Instant>)> = Mutex::new((0, None));

pub struct Done {
    /// 没存成文件时为空
    path: Option<String>,
    /// 截图的内容；录屏没有
    png: Option<Vec<u8>>,
    seconds: f64,
    marked: bool,
    copied: bool,
    /// 没做成的那一半，和怎么解决
    trouble: Option<(String, Fix)>,
    /// 写完后剪贴板的变化次数。变了就是用户又复制了别的
    stamp: AtomicIsize,
    count: usize,
}
impl Done {
    fn new(path: Option<String>, png: Option<Vec<u8>>, seconds: f64, marked: bool, copied: bool, trouble: Option<(String, Fix)>) -> Self {
        let mut run = RUN.lock().unwrap();
        let count = if run.1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) { run.0 + 1 } else { 1 };
        *run = (count, Some(Instant::now()));
        Self { path, png, seconds, marked, copied, trouble, stamp: AtomicIsize::new(platform::clipboard_stamp()), count }
    }
    fn copy(&self) -> Result<(), String> {
        match (&self.png, &self.path) { (Some(png), _) => clipboard::write_image(png)?, (_, Some(path)) => clipboard::write_files(vec![path.clone()])?, _ => return Err("内容已经不在了".into()) }
        self.stamp.store(platform::clipboard_stamp(), SeqCst);
        Ok(())
    }
    pub fn file(&self) -> Option<&str> { self.path.as_deref() }
    pub fn image(&self) -> Option<&[u8]> { self.png.as_deref() }
}

/// 没做成时，一个能直接解决的按钮
#[derive(Clone, Copy, PartialEq)]
pub enum Fix { Allow, Place, Space, Copy, Shot(capture::Shot), Record([i32; 4]), RecordPlace([i32; 4]) }
impl Fix {
    fn label(self) -> &'static str {
        match self {
            Self::Allow => "去开启权限", Self::Place | Self::RecordPlace(_) => "换个位置保存", Self::Space => "去清理空间",
            Self::Copy => "再复制一次", Self::Shot(_) => "再截一次", Self::Record(_) => "重新录",
        }
    }
}
#[derive(Clone)]
pub struct Trouble { title: String, detail: String, fix: Fix }

#[derive(Clone, serde::Serialize)]
pub struct View {
    title: String,
    /// 顺利时为空，由网页按有没有粘贴的去向来写
    detail: String,
    /// 录像的大小
    size: String,
    /// 有一半没做成，或整个没做成
    bad: bool,
    fix: Option<&'static str>,
    movie: bool,
    /// 可以转成 GIF
    gif: bool,
    seconds: f64,
    thumb: Option<String>,
    saved: bool,
    /// 还能再标注
    annotate: bool,
    to: Option<Front>,
    /// 没有“辅助功能”权限，不能替用户粘贴
    locked: bool,
    count: usize,
    /// 按 Esc 能关掉，见 watch_escape
    esc: bool,
}
fn can_paste() -> bool { platform::permissions().is_some_and(|p| p.0) }
pub fn view(done: &Done) -> View {
    let movie = done.png.is_none();
    let made = done.path.as_ref().is_some_and(|p| p.ends_with(".gif")); // 由录像转成的
    let what = if made { "GIF " } else if movie { "录屏" } else { "截图" };
    // 录屏只复制，不提议粘贴到哪个应用：录完不一定是要发给谁
    let to = BEFORE.lock().unwrap().clone().filter(|a| !movie && can_paste() && platform::alive(a.pid));
    let size = done.path.as_ref().filter(|_| movie).map(|p| platform::file_size(std::fs::metadata(p).map_or(0, |m| m.len()))).unwrap_or_default();
    let (title, detail) = match &done.trouble {
        Some((why, Fix::Copy)) => (format!("{what}已保存，但没有复制"), why.clone()),
        Some((why, Fix::Space | Fix::Record(_))) => (format!("{what}只保住了前面一段"), why.clone()),
        Some((why, _)) => (format!("{what}已复制，但没存成文件"), why.clone()),
        None => (format!("{what}已{}", if movie { "保存" } else { "复制" }), String::new()),
    };
    let thumb = done.path.as_ref().and_then(|p| platform::thumbnail(p, 320.0)).or_else(|| done.png.clone()).map(|png| overlay::data_url(&png));
    View {
        title, detail, size, thumb, movie, gif: movie && !made && done.path.is_some(), bad: done.trouble.is_some(), fix: done.trouble.as_ref().map(|t| t.1.label()), seconds: done.seconds,
        saved: done.path.is_some(), annotate: !movie && !done.marked, locked: !movie && !can_paste(), to, count: done.count, esc: can_paste(),
    }
}
pub fn trouble_view(t: &Trouble) -> View {
    View { title: t.title.clone(), detail: t.detail.clone(), size: String::new(), bad: true, fix: Some(t.fix.label()), movie: false, gif: false, seconds: 0.0, thumb: None, saved: false, annotate: false, to: None, locked: false, count: 1, esc: can_paste() }
}

// ---- 出卡片 ----

/// 一句话。正在录屏时说在控制条上，正在选区时不打断。不能在主线程调用。
pub fn say(app: &AppHandle, note: Note) {
    if capture::recording() { let _ = app.emit("hud-say", note.text); }
    else if !overlay::picking() { overlay::note(app, note); }
}
/// 没做成：说清原因，给一个按钮。不能在主线程调用。
pub fn trouble(app: &AppHandle, title: &str, detail: &str, fix: Fix) {
    if capture::recording() { return say(app, Note { text: title.into(), ..Default::default() }); }
    if overlay::picking() { return; }
    if let Some(area) = overlay::screen_rect(app) { overlay::show_hud(app, Hud::Trouble(Trouble { title: title.into(), detail: detail.into(), fix }), area); }
}
/// 截图好了。png 已经处理过，kept 是 capture::keep_shot 的结果
pub fn shot(app: &AppHandle, png: Vec<u8>, kept: capture::Kept, marked: bool, area: [i32; 4]) {
    let trouble = match (&kept.copied, &kept.path) { (Err(e), _) => Some((e.clone(), Fix::Copy)), (_, Err(e)) => Some((e.clone(), Fix::Place)), _ => None };
    let done = Done::new(kept.path.ok(), Some(png), 0.0, marked, kept.copied.is_ok(), trouble);
    if capture::recording() { return say(app, Note { text: "截图已复制".into(), ..Default::default() }); }
    if !overlay::picking() { overlay::show_hud(app, Hud::Done(Arc::new(done)), area); } // 已经在截下一张了，就不出这一张的
}
/// 录屏好了。cut：没录完整的原因
pub fn movie(app: &AppHandle, path: String, seconds: f64, copied: Result<(), String>, cut: Option<String>, area: [i32; 4]) {
    let trouble = cut.map(|why| { let fix = if why.starts_with("磁盘") { Fix::Space } else { Fix::Record(area) }; (why, fix) }).or_else(|| copied.as_ref().err().map(|e| (e.clone(), Fix::Copy)));
    overlay::show_hud(app, Hud::Done(Arc::new(Done::new(Some(path), None, seconds, false, copied.is_ok(), trouble))), area);
}

/// 卡片开着时按 Esc 就收起。只是旁听，不截走：Esc 照样送到用户正在用的应用，卡片也不接收键盘。
/// 除了“是不是 Esc”什么都不看，卡片一收就停。系统只在有“辅助功能”权限时才让旁听，没有时只能点关闭。
fn watch_escape(app: &AppHandle, turn: u32) {
    use objc2::{rc::Retained, runtime::AnyObject};
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};
    thread_local! { static WATCH: std::cell::RefCell<Option<(u32, Retained<AnyObject>)>> = const { std::cell::RefCell::new(None) }; }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let now = overlay::hud_turn();
        // 新卡片的旁听可能已经装上了，旧的来收尾时不能把它拆掉
        if WATCH.with_borrow(|w| w.as_ref().is_some_and(|w| w.0 != now)) { if let Some((_, old)) = WATCH.take() { unsafe { NSEvent::removeMonitor(&old) }; } }
        if now != turn || !can_paste() { return; }
        let heard = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| {
            let event = unsafe { event.as_ref() };
            let held = NSEventModifierFlags::Command | NSEventModifierFlags::Option | NSEventModifierFlags::Control | NSEventModifierFlags::Shift;
            if event.keyCode() == 53 && !event.modifierFlags().intersects(held) && overlay::hud_turn() == turn { overlay::hide_hud(&handle); }
        });
        WATCH.set(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &heard).map(|m| (turn, m)));
        if crate::diag::selftest() { println!("  [旁听 Esc：{}]", WATCH.with_borrow(|w| w.is_some())); }
    });
}

/// 卡片开着时：鼠标的位置告诉网页（窗口不接收键盘，系统不保证送来悬停），换了应用就更新粘贴的去向。
pub fn watch(app: &AppHandle, turn: u32) {
    let app = app.clone();
    let closable = overlay::closable();
    if closable { watch_escape(&app, turn); }
    std::thread::spawn(move || {
        let (mut last, mut front) = (None, platform::front_app().map(|f| f.pid));
        let mut to = BEFORE.lock().unwrap().as_ref().map(|f| f.pid);
        for n in 0u64.. {
            std::thread::sleep(Duration::from_millis(80));
            if overlay::hud_turn() != turn { if closable { watch_escape(&app, turn); } return; } // 换了内容或收起了，停止旁听
            overlay::tell_mouse(&app, "hud", &mut last);
            if n % 6 != 0 || !overlay::card_open() { continue; }
            let now = platform::front_app();
            let switched = now.as_ref().is_some_and(|f| front != Some(f.pid));
            if switched { front = now.as_ref().map(|f| f.pid); to = front; let _ = app.emit("hud-to", now.filter(|_| can_paste())); }
            else if to.is_some_and(|pid| !platform::alive(pid)) { to = None; let _ = app.emit("hud-to", None::<Front>); }
        }
    });
}

// ---- 卡片上的按钮 ----

/// 切回那个应用再粘贴。只在用户点了之后发生；没切回去就不发按键，免得粘错地方。
fn paste(app: &AppHandle, done: &Done, to: Front) -> Result<(), String> {
    if !can_paste() { return Err("没有“辅助功能”权限，请按 ⌘V 粘贴".into()); }
    if !platform::alive(to.pid) { return Err(format!("{} 已经退出，请换个地方按 ⌘V", to.name)); }
    if platform::clipboard_stamp() != done.stamp.load(SeqCst) || !done.copied { done.copy()?; } // 用户又复制了别的
    overlay::hide_hud_and_wait(app);
    if crate::diag::selftest() { println!("  [粘贴到 {}]", to.name); return Ok(()); }
    let result = if platform::bring_front(to.pid) { platform::paste_into(Some(to.pid)) } else { Err(String::new()) };
    if result.is_err() { say(app, Note { text: format!("没能粘贴到 {}", to.name), detail: "内容已复制，请按 ⌘V".into(), warn: true, ..Default::default() }); }
    Ok(())
}

/// 太长的 GIF 又大又慢，没有人想要
pub const GIF_LIMIT: f64 = 300.0;
/// 超过这么久先提醒一句，和 hud.ts 一致
pub const GIF_EASY: f64 = 30.0;
/// 录像转成 GIF，放在录像旁边，复制好，再出一张卡片。录像留着。
pub fn to_gif(app: &AppHandle, from: String, seconds: f64) -> Result<(), String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if seconds > GIF_LIMIT { return Err("超过 5 分钟，不适合转成 GIF".into()); }
    if BUSY.swap(true, SeqCst) { return Err("上一个 GIF 还在转，请稍等".into()); }
    let app = app.clone();
    std::thread::spawn(move || {
        overlay::note(&app, Note { text: "正在转成 GIF…".into(), busy: true, ..Default::default() });
        let to = std::path::Path::new(&from).with_extension("gif");
        let mut told = 0;
        let result = crate::gif::convert(&from, &to, seconds, |p| if p >= told + 5 {
            told = p;
            if !capture::recording() { let _ = app.emit("hud-say", format!("正在转成 GIF… {p}%")); } // 又在录屏时，不占用控制条
        });
        BUSY.store(false, SeqCst);
        let to = to.to_string_lossy().into_owned();
        let copied = result.and_then(|()| {
            clipboard::remember(&app, launcher_core::history::ClipKind::File, to.as_bytes(), None, Some(clipboard::own("GIF")));
            Ok(clipboard::write_files(vec![to.clone()]))
        });
        capture::wait_picking();
        match copied {
            Err(e) => say(&app, Note { text: "没能转成 GIF".into(), detail: e, warn: true, ..Default::default() }),
            Ok(_) if !capture::idle() => say(&app, Note { text: "GIF 已保存".into(), ..Default::default() }),
            Ok(copied) => if let Some(area) = overlay::screen_rect(&app) { movie(&app, to, seconds, copied, None, area); },
        }
    });
    Ok(())
}

pub fn act(app: &AppHandle, done: Arc<Done>, action: &str, to: Option<Front>) -> Result<(), String> {
    let path = || done.path.clone().filter(|p| std::path::Path::new(p).exists()).ok_or("文件已被移走或删除");
    let png = || done.png.clone().ok_or("内容已经不在了");
    match action {
        "paste" => paste(app, &done, to.ok_or("没有可以粘贴的应用")?)?,
        "open" => { tauri_plugin_opener::open_path(path()?, None::<&str>).map_err(|e| format!("无法打开：{e}"))?; overlay::hide_hud(app); }
        "reveal" => { tauri_plugin_opener::reveal_item_in_dir(path()?).map_err(|e| format!("无法定位：{e}"))?; overlay::hide_hud(app); }
        "copy" => done.copy()?,
        "gif" => to_gif(app, path()?, done.seconds)?,
        "annotate" => { overlay::open_editor(app, png()?)?; overlay::hide_hud(app); }
        "float" => { overlay::float_image(app, png()?, None)?; overlay::hide_hud(app); }
        "ocr" => { let png = png()?; overlay::hide_hud(app); capture::read_shot(app, &png); }
        "recent" => { overlay::hide_hud(app); panel::show(app, panel::Mode::Shots); }
        "allow_paste" => { platform::open_permission("paste")?; overlay::hide_hud(app); }
        "delete" => {
            let kept = done.png.is_some() && app.state::<Shared>().lock().unwrap().history.is_some();
            overlay::throw_away(app, path()?, if kept { "剪贴板历史里还有一份" } else { "" });
            let mut run = RUN.lock().unwrap();
            run.0 = run.0.saturating_sub(1);
        }
        "fix" => match done.trouble.as_ref().map(|t| t.1) {
            Some(Fix::Copy) => { done.copy()?; overlay::note(app, Note { text: "已复制，可以直接粘贴".into(), ..Default::default() }); }
            Some(Fix::Place) => {
                let (png, area) = (png()?, overlay::screen_rect(app).ok_or("找不到屏幕")?);
                if !capture::choose_folder(app)? { return Ok(()); }
                let path = capture::save_shot(app, &png)?;
                overlay::show_hud(app, Hud::Done(Arc::new(Done::new(Some(path), Some(png), 0.0, done.marked, true, None))), area);
            }
            Some(fix) => solve(app, fix)?,
            None => {}
        },
        _ => {}
    }
    Ok(())
}
pub fn act_trouble(app: &AppHandle, t: Trouble, action: &str) -> Result<(), String> { if action == "fix" { solve(app, t.fix) } else { Ok(()) } }
fn solve(app: &AppHandle, fix: Fix) -> Result<(), String> {
    match fix {
        Fix::Allow => platform::open_permission("screen")?,
        Fix::Space => tauri_plugin_opener::open_url("x-apple.systempreferences:com.apple.settings.Storage", None::<&str>).map_err(|e| format!("无法打开系统设置：{e}"))?,
        Fix::RecordPlace(rect) => { if !capture::choose_folder(app)? { return Ok(()); } overlay::hide_hud(app); return { capture::prepare(app, rect); Ok(()) } }
        Fix::Record(rect) => { overlay::hide_hud(app); capture::prepare(app, rect); return Ok(()); }
        Fix::Shot(shot) => { overlay::hide_hud(app); return capture::shoot(app, shot); }
        Fix::Place | Fix::Copy => {}
    }
    overlay::hide_hud(app);
    Ok(())
}
