//! 面板之外的小窗口：录屏选区、贴在屏幕上的图片、截图标注。
use base64::Engine;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use crate::{capture, clipboard, ocr, platform};
use launcher_core::history::ClipKind;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// 贴图和标注窗口各自显示的图片，按窗口名存放
#[derive(Default)]
pub struct Images(Mutex<HashMap<String, Vec<u8>>>);

pub fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

/// 位置和大小，全局坐标，单位是点：x、y、宽、高
pub type Rect = [f64; 4];

/// 离这个点最近的屏幕是第几块；点在屏幕里时就是那一块。
fn nearest((x, y): (f64, f64), screens: &[Rect]) -> Option<usize> {
    let away = |[l, t, w, h]: Rect| {
        // 右边和下边的线属于下一块屏幕，所以算作离开了一点点
        let gap = |v: f64, from: f64, len: f64| if v < from { from - v } else if v >= from + len { v - from - len + 0.5 } else { 0.0 };
        gap(x, l, w).hypot(gap(y, t, h))
    };
    (0..screens.len()).min_by(|a, b| away(screens[*a]).total_cmp(&away(screens[*b])))
}
/// 鼠标所在的屏幕：（范围，缩放），单位是点。
/// macOS 上不能用 cursor_position 加 monitor_from_point：前者按主屏幕的缩放放大过，后者却按没放大的算，
/// 主屏幕是 Retina 时，鼠标在另一块屏幕上多半会找不到，退回主屏幕。
pub fn screen(app: &AppHandle) -> Result<(Rect, f64), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    {
        let all = monitors(app)?;
        let at = platform::mouse().ok_or("读不到鼠标位置")?;
        let (rect, _, scale) = nearest(at, &all.iter().map(|m| m.0).collect::<Vec<_>>()).map(|i| all[i]).ok_or("找不到屏幕")?;
        Ok((rect, scale))
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Windows 的鼠标和屏幕位置都是实际像素，直接比较
        let (at, all) = (app.cursor_position()?, app.available_monitors()?);
        let rects: Vec<Rect> = all.iter().map(|m| [m.position().x.into(), m.position().y.into(), m.size().width.into(), m.size().height.into()]).collect();
        let monitor = nearest((at.x, at.y), &rects).map(|i| &all[i]).ok_or("找不到屏幕")?;
        let scale = monitor.scale_factor();
        let (pos, size) = (monitor.position().to_logical::<f64>(scale), monitor.size().to_logical::<f64>(scale));
        Ok(([pos.x, pos.y, size.width, size.height], scale))
    }
}

/// 供全屏截图和录屏使用。只能在非主线程调用。
#[cfg(target_os = "macos")]
pub fn screen_rect(app: &AppHandle) -> Option<[i32; 4]> {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || { let _ = tx.send(screen(&handle).ok()); }).ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(1)).ok()?.map(|(r, _)| r.map(|v| v.round() as i32))
}

/// 选区、标注、录屏提示这几种窗口：第一次用时创建，之后重复使用（原因见 panel::put_away）。
/// 重新加载页面会清掉上次的内容。页面画好后自己请求显示，避免白屏一闪。只能在主线程调用。
fn open_page(app: &AppHandle, label: &str, page: &str, [x, y, w, h]: Rect, cover: bool) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(window) = app.get_webview_window(label) {
        window.set_size(LogicalSize::new(w, h))?;
        window.set_position(LogicalPosition::new(x, y))?;
        return Ok(window.eval("location.reload()")?);
    }
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .position(x, y).inner_size(w, h)
        .decorations(false).resizable(false).always_on_top(true).skip_taskbar(true).accept_first_mouse(true).visible(false);
    #[cfg(target_os = "macos")]
    let window = if cover { window.transparent(true).shadow(false) } else { window };
    let window = window.build()?;
    #[cfg(target_os = "macos")]
    crate::panel::into_panel(&window, cover)?;
    let _ = (&window, cover);
    Ok(())
}

// ---- 选区：截图、识字、录屏共用。录制中同一个窗口只剩边框，鼠标可以穿过 ----

#[cfg(target_os = "macos")]
pub use region::*;
#[cfg(target_os = "macos")]
mod region {
    use super::*;
    use crate::capture;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Condvar};
    use std::time::Duration;
    use tauri::ipc::Response;

    #[derive(Clone, Copy, PartialEq, serde::Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Purpose { Record, Shot, Text }
    #[derive(Clone, Copy, PartialEq, serde::Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Stage { Pick, Count, Frame }
    #[derive(Clone, serde::Serialize)]
    pub struct Region {
        purpose: Purpose,
        stage: Stage,
        /// 以下位置都以这块屏幕的左上角为原点
        rect: Option<Rect>,
        last: Option<Rect>,
        windows: Vec<platform::Window>,
        countdown: bool,
        /// 第几次打开。收尾时只收自己这一次的
        #[serde(skip)]
        turn: u32,
        #[serde(skip)]
        screen: Rect,
    }
    static REGION: Mutex<Option<Region>> = Mutex::new(None);
    /// 上次录的区域（全局坐标），只在这次运行期间记着
    static LAST: Mutex<Option<Rect>> = Mutex::new(None);
    static TURN: AtomicU32 = AtomicU32::new(0);
    /// 截图上画了东西，不问不能丢
    static MARKED: AtomicBool = AtomicBool::new(false);
    /// 用户已经开始选，窗口不再跟着鼠标换屏幕
    static HELD: AtomicBool = AtomicBool::new(false);
    /// 截图时定格的画面，另一个线程取好后放进来。收起选区时就丢掉
    type Frozen = Arc<(Mutex<Option<Result<Vec<u8>, String>>>, Condvar)>;
    static FROZEN: Mutex<Option<Frozen>> = Mutex::new(None);

    fn inside([x, y, w, h]: Rect, s: Rect) -> bool {
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        cx >= s[0] && cx < s[0] + s[2] && cy >= s[1] && cy < s[1] + s[3]
    }
    fn shift([x, y, w, h]: Rect, by: Rect) -> Rect { [x - by[0], y - by[1], w, h] }

    /// rect 为全局坐标；倒数和录制时必须有。
    pub fn pick(app: &AppHandle, purpose: Purpose, stage: Stage, rect: Option<[i32; 4]>) -> Result<(), String> {
        let handle = app.clone();
        app.run_on_main_thread(move || if let Err(e) = open(&handle, purpose, stage, rect.map(|r| r.map(f64::from))) {
            *REGION.lock().unwrap() = None;
            crate::panel::show_message(&handle, &format!("无法显示选区：{e}"), true);
        }).map_err(|e| e.to_string())
    }
    fn open(app: &AppHandle, purpose: Purpose, stage: Stage, rect: Option<Rect>) -> Result<(), Box<dyn std::error::Error>> {
        let screen = match rect { Some(r) => monitors(app)?.into_iter().map(|m| m.0).find(|s| inside(r, *s)), None => None }.map_or_else(|| screen(app).map(|s| s.0), Ok)?;
        // 趁自己的窗口还没出来、别人的菜单还没收起，先把画面定格
        *FROZEN.lock().unwrap() = (purpose != Purpose::Record).then(|| {
            let slot = Frozen::default();
            let (out, scale) = (slot.clone(), monitors(app).ok().and_then(|m| m.into_iter().find(|m| m.0 == screen)).map_or(2.0, |m| m.2));
            std::thread::spawn(move || { *out.0.lock().unwrap() = Some(crate::record::freeze(screen, scale)); out.1.notify_all(); });
            slot
        });
        let windows = if stage == Stage::Pick { platform::windows_on(screen) } else { Vec::new() };
        *REGION.lock().unwrap() = Some(Region {
            purpose, stage, windows, screen, turn: TURN.fetch_add(1, Relaxed),
            rect: rect.map(|r| shift(r, screen)),
            last: LAST.lock().unwrap().filter(|r| purpose == Purpose::Record && inside(*r, screen)).map(|r| shift(r, screen)),
            countdown: app.state::<crate::store::Shared>().lock().unwrap().settings.rec_countdown,
        });
        HELD.store(rect.is_some(), Relaxed);
        MARKED.store(false, Relaxed);
        open_page(app, "region", "region.html", screen, true)?;
        if stage == Stage::Pick { drop_card(app); if rect.is_none() { follow(app.clone(), screen); } }
        Ok(())
    }
    /// 还没开始选时，鼠标移到另一块屏幕，选区就跟过去。
    fn follow(app: AppHandle, from: Rect) {
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let Some((purpose, here)) = REGION.lock().unwrap().as_ref().filter(|r| r.stage == Stage::Pick).map(|r| (r.purpose, r.screen)) else { return };
            if HELD.load(Relaxed) || here != from { return; }
            if screen_rect(&app).is_some_and(|r| r.map(f64::from) != from.map(f64::round)) {
                let handle = app.clone();
                // 这期间可能刚按了 Esc 或开始选了，到主线程上再确认一次
                let _ = app.run_on_main_thread(move || if picking() && !HELD.load(Relaxed) { let _ = pick(&handle, purpose, Stage::Pick, None); });
                return;
            }
        });
    }

    #[tauri::command]
    pub fn region_state() -> Option<Region> { REGION.lock().unwrap().clone() }
    /// 定格的画面。取不到就收起选区，说明原因。
    #[tauri::command(async)]
    pub fn region_image(app: AppHandle) -> Result<Response, String> {
        let slot = FROZEN.lock().unwrap().clone().ok_or("没有画面")?;
        let turn = turn().ok_or("截图已经取消")?;
        let done = slot.1.wait_timeout_while(slot.0.lock().unwrap(), Duration::from_secs(12), |r| r.is_none()).map_err(|e| e.to_string())?.0;
        match done.as_ref() {
            Some(Ok(data)) => Ok(Response::new(data.clone())),
            other => {
                let why = match other { Some(Err(e)) => e.clone(), _ => "系统没有响应".into() };
                if close_turn(&app, turn) {
                    capture::reframe(&app);
                    crate::card::trouble(&app, "截图没有成功", &why, crate::card::Fix::Shot(capture::Shot::Area));
                }
                Err(why)
            }
        }
    }
    /// 选好、画好了。how：copy 复制并存一份；float 贴到屏幕，也存一份；text 识别文字。marked：画过东西。出错时不收起，画好的东西还在。
    #[tauri::command(async)]
    pub fn region_use(app: AppHandle, request: Request<'_>) -> Result<(), String> {
        let png = png_body(&request)?;
        let head = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default();
        let (screen, turn) = REGION.lock().unwrap().as_ref().map(|r| (r.screen, r.turn)).ok_or("截图已经取消")?;
        let kept = match head("how") {
            "text" => None,
            "float" => {
                let at: Vec<f64> = head("at").split(',').filter_map(|v| v.parse().ok()).collect();
                float_image(&app, png.clone(), <Rect>::try_from(at).ok().map(|r| [r[0] + screen[0], r[1] + screen[1], r[2], r[3]]))?;
                if let Err(e) = capture::save_shot(&app, &png) { eprintln!("{e}"); } // 关掉贴图后还能找回
                None
            }
            _ => Some(capture::keep_shot(&app, &png)?),
        };
        if close_turn(&app, turn) { capture::reframe(&app); }
        match kept {
            Some(kept) => crate::card::shot(&app, png, kept, head("marked") == "true", screen.map(|v| v.round() as i32)),
            None if head("how") == "text" => capture::read_shot(&app, &png),
            None => {}
        }
        Ok(())
    }
    /// 画了东西，或都撤销了。
    #[tauri::command]
    pub fn region_marked(on: bool) { MARKED.store(on, Relaxed); }
    #[tauri::command]
    pub fn region_held() { HELD.store(true, Relaxed); }
    #[tauri::command]
    pub fn region_ready(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
        let Some(stage) = REGION.lock().unwrap().as_ref().map(|r| r.stage) else { return Ok(()) };
        // 先定好能不能穿过再显示：录制中的边框绝不能挡住鼠标
        window.set_ignore_cursor_events(stage == Stage::Frame).map_err(|e| e.to_string())?;
        if stage == Stage::Frame { crate::panel::show_quietly(&app, "region"); } else { crate::panel::show_panel(&app, "region"); }
        if stage == Stage::Frame { refresh_hud(&app); } // 让边框知道现在是否暂停
        Ok(())
    }
    /// 要录的区域选好了；rect 为空表示取消。
    #[tauri::command]
    pub fn region_done(app: AppHandle, rect: Option<Rect>, keep: Option<Rect>) {
        let region = REGION.lock().unwrap().take();
        put_region_away(&app);
        let Some(region) = region else { return capture::reframe(&app) };
        let Some(rect) = rect else {
            // 取消时也记住选好的区域，误按 Esc 后按 R 就能找回
            if let (Purpose::Record, Some(k)) = (region.purpose, keep) { *LAST.lock().unwrap() = Some([k[0] + region.screen[0], k[1] + region.screen[1], k[2], k[3]]); }
            return capture::reframe(&app);
        };
        let rect = [rect[0] + region.screen[0], rect[1] + region.screen[1], rect[2], rect[3]];
        if region.purpose != Purpose::Record { return; }
        *LAST.lock().unwrap() = Some(rect);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120)); // 等遮罩从屏幕上消失
            capture::begin(&app, rect.map(|v| v.round() as i32));
        });
    }
    /// 截图时选好的区域改成录屏：收起定格的画面，倒数后开始录。
    #[tauri::command]
    pub fn region_film(app: AppHandle, rect: Rect) -> Result<(), String> {
        if !capture::idle() { return Err("正在录屏，停止后再试".into()); }
        let region = REGION.lock().unwrap().take_if(|r| r.purpose == Purpose::Shot && r.stage == Stage::Pick).ok_or("截图已经取消")?;
        put_region_away(&app);
        let rect = [rect[0] + region.screen[0], rect[1] + region.screen[1], rect[2], rect[3]];
        *LAST.lock().unwrap() = Some(rect);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120)); // 等定格的画面从屏幕上消失
            capture::prepare(&app, rect.map(|v| v.round() as i32));
        });
        Ok(())
    }
    /// 正在选区或倒数，还没开始录。
    pub fn picking() -> bool { REGION.lock().unwrap().as_ref().is_some_and(|r| r.stage != Stage::Frame) }
    /// 正在标注，画的东西还没存
    pub fn marking() -> bool { MARKED.load(Relaxed) && picking() }
    /// 要做别的了：正在选区或倒数就收起，录制中的边框不动。画过东西时只在页面里问一句，返回 false。
    pub fn leave_picking(app: &AppHandle) -> bool {
        if marking() { let _ = tauri::Emitter::emit(app, "region-ask", ()); return false; }
        if picking() { close_region(app); capture::reframe(app); }
        true
    }
    fn turn() -> Option<u32> { REGION.lock().unwrap().as_ref().map(|r| r.turn) }
    /// 只收起这一次打开的；用户已经又开了新的就不动。
    fn close_turn(app: &AppHandle, mine: u32) -> bool { turn() == Some(mine) && close_region(app) }
    /// 收起录屏的边框或倒数，不动截图。
    pub fn close_frame(app: &AppHandle) { if REGION.lock().unwrap().as_ref().is_some_and(|r| r.purpose == Purpose::Record) { close_region(app); } }
    /// 选区盖着整块屏幕，键盘被别的应用拿走后 Esc 会失灵，所以立刻拿回来。
    pub fn keep_keyboard(app: &AppHandle) {
        if !picking() { return; }
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let shown = handle.get_webview_window("region").is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_focused().unwrap_or(true));
                if picking() && shown { crate::panel::show_panel(&handle, "region"); }
            });
        });
    }
    /// 收起选区或录制边框。返回之前是否开着。
    pub fn close_region(app: &AppHandle) -> bool {
        let was = REGION.lock().unwrap().take().is_some();
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || if REGION.lock().unwrap().is_none() { put_region_away(&handle) }); // 可能紧接着又开了新的
        was
    }
    fn put_region_away(app: &AppHandle) {
        crate::panel::put_away(app, "region");
        // 定格的画面有几十 MB，页面重新加载成空白的才会释放
        if FROZEN.lock().unwrap().take().is_some() { if let Some(window) = app.get_webview_window("region") { let _ = window.eval("location.reload()"); } }
    }
}

/// 各块屏幕：（范围，除去菜单栏和程序坞的范围，缩放）
#[cfg(target_os = "macos")]
pub fn monitors(app: &AppHandle) -> tauri::Result<Vec<(Rect, Rect, f64)>> {
    Ok(app.available_monitors()?.iter().map(|m| {
        let k = m.scale_factor();
        let rect = |p: &tauri::PhysicalPosition<i32>, s: &tauri::PhysicalSize<u32>| { let (p, s) = (p.to_logical::<f64>(k), s.to_logical::<f64>(k)); [p.x, p.y, s.width, s.height] };
        (rect(m.position(), m.size()), rect(&m.work_area().position, &m.work_area().size), k)
    }).collect())
}
#[cfg(target_os = "macos")]
fn monitor_at(app: &AppHandle, area: [i32; 4]) -> Option<(Rect, Rect, f64)> {
    let [x, y, w, h] = area.map(f64::from);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    monitors(app).ok()?.into_iter().find(|(r, ..)| cx >= r[0] && cx < r[0] + r[2] && cy >= r[1] && cy < r[1] + r[3])
}
/// 这块区域所在屏幕的缩放。不能在主线程调用。
#[cfg(target_os = "macos")]
pub fn scale_at(app: &AppHandle, area: [i32; 4]) -> f64 {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || { let _ = tx.send(monitor_at(&handle, area).map(|m| m.2)); });
    rx.recv_timeout(std::time::Duration::from_secs(1)).ok().flatten().unwrap_or(2.0)
}

// ---- 录屏控制条和录完的卡片：同一个窗口 ----

#[cfg(target_os = "macos")]
pub use hud::*;
#[cfg(any(target_os = "macos", test))]
mod hud {
    use super::Rect;
    /// 窗口比看得见的部分大一圈，留给阴影。和 src/hud.css 对应
    pub const BAR: (f64, f64) = (420.0, 96.0);
    pub const CARD: (f64, f64) = (336.0, 392.0);
    const EDGE: f64 = 24.0;

    /// 控制条的位置：录制区域下方，放不下就上方，再不行放旁边，最后才压在里面。和 region.ts 的 place 一致。
    pub fn hud_place(area: Rect, screen: Rect) -> (f64, f64) {
        const GAP: f64 = 14.0;
        const WIDTH: f64 = 320.0; // 控制条平时的宽度
        let (w, h) = (BAR.0, BAR.1 - 2.0 * EDGE);
        let (left, top, right, bottom) = (screen[0], screen[1] + 34.0, screen[0] + screen[2], screen[1] + screen[3]);
        let middle = |cx: f64| (cx - w / 2.0).clamp(left - (w - WIDTH) / 2.0 + 10.0, right - w + (w - WIDTH) / 2.0 - 10.0);
        let (below, above) = (area[1] + area[3] + GAP, area[1] - GAP - h);
        let side = area[1] + (area[3] - h) / 2.0;
        let (after, before) = (area[0] + area[2] + GAP, area[0] - GAP - WIDTH);
        let inner = (w - WIDTH) / 2.0;
        let (x, y) = if below + h + 10.0 <= bottom { (middle(area[0] + area[2] / 2.0), below) }
            else if above >= top { (middle(area[0] + area[2] / 2.0), above) }
            else if after + WIDTH + 10.0 <= right { (after - inner, side) }
            else if before >= left + 10.0 { (before - inner, side) }
            else { (middle(area[0] + area[2] / 2.0), bottom.min(area[1] + area[3]) - h - 96.0) };
        (x, y - EDGE)
    }

    /// 完成卡片放在哪个角：平时右下，盖住正在打字的地方时换左下、右上。都盖住就还是右下。
    pub fn card_place(free: Rect, typing: Option<Rect>) -> (f64, f64) {
        let (l, t, r, b) = (free[0], free[1], free[0] + free[2] - CARD.0, free[1] + free[3] - CARD.1);
        let clear = |&(x, y): &(f64, f64)| typing.is_none_or(|k| x + EDGE >= k[0] + k[2] || x + CARD.0 - EDGE <= k[0] || y + EDGE >= k[1] + k[3] || y + CARD.1 - EDGE <= k[1]);
        [(r, b), (l, b), (r, t)].into_iter().find(clear).unwrap_or((r, b))
    }

    #[cfg(target_os = "macos")]
    pub use window::*;
    #[cfg(target_os = "macos")]
    mod window {
        use super::super::*;
        use super::{card_place, hud_place, BAR, CARD};
        use crate::card::{self, Done, Trouble};
        use std::sync::Arc;
        use tauri::Emitter;

        #[derive(Clone)]
        pub enum Hud {
            Recording,
            Done(Arc<Done>),
            Trouble(Trouble),
            Note(Note),
        }
        /// 屏幕下方的一句话，不接收键盘，过一会儿自己消失。
        #[derive(Clone, Default, serde::Serialize)]
        pub struct Note {
            pub text: String,
            pub detail: String,
            /// 还在进行，等结果来替换
            pub busy: bool,
            /// 刚删除的，可以放回
            pub undo: bool,
            /// 没做成
            pub warn: bool,
        }
        /// 刚删除的截图或录像。等“放回”的机会过去才真的移到废纸篓：移进去以后，系统不一定允许我们再拿出来。
        static TRASH: Mutex<Option<String>> = Mutex::new(None);
        pub fn flush_trash() {
            let path = TRASH.lock().unwrap().take();
            if let Some(Err(e)) = path.map(|p| platform::trash(&p)) { eprintln!("{e}"); }
        }
        static HUD: Mutex<Option<Hud>> = Mutex::new(None);
        /// 每次换内容或收起都加一，盯着旧内容的线程据此退出
        static TURN: AtomicU32 = AtomicU32::new(0);
        pub fn hud_turn() -> u32 { TURN.load(Relaxed) }
        pub fn card_open() -> bool { matches!(*HUD.lock().unwrap(), Some(Hud::Done(_))) }
        /// 按 Esc 可以收起的：完成卡片和没做成的卡片。录制中的控制条、“放回”不算
        pub fn closable() -> bool { matches!(*HUD.lock().unwrap(), Some(Hud::Done(_) | Hud::Trouble(_))) }
        #[derive(Clone, serde::Serialize)]
        #[serde(tag = "state", rename_all = "snake_case")]
        pub enum View {
            Recording { elapsed: i64, paused: bool, hotkey: String },
            Card(card::View),
            Note(Note),
        }

        /// area 为录制区域。控制条跟着它走，卡片放在它所在屏幕的右下角。
        pub fn show_hud(app: &AppHandle, hud: Hud, area: [i32; 4]) {
            let handle = app.clone();
            let typing = if matches!(hud, Hud::Done(_) | Hud::Trouble(_)) { platform::typing_at() } else { None };
            let _ = app.run_on_main_thread(move || {
                let open = || -> Result<(), Box<dyn std::error::Error>> {
                    let (screen, free, _) = match monitor_at(&handle, area) {
                        Some(m) => m,
                        // 录的那块屏幕已经拔掉了，改在鼠标所在的屏幕上显示
                        None => { let (s, _) = super::super::screen(&handle)?; monitors(&handle)?.into_iter().find(|m| m.0 == s).unwrap_or((s, s, 1.0)) }
                    };
                    let (at, size) = match hud {
                        Hud::Recording => (hud_place(area.map(f64::from), screen), BAR),
                        Hud::Note(_) => ((free[0] + (free[2] - BAR.0) / 2.0, free[1] + free[3] - BAR.1 - 40.0), BAR),
                        Hud::Done(_) | Hud::Trouble(_) => (card_place(free, typing), CARD),
                    };
                    if !matches!(&hud, Hud::Note(n) if n.undo) { std::thread::spawn(flush_trash); }
                    *HUD.lock().unwrap() = Some(hud);
                    TURN.fetch_add(1, Relaxed);
                    open_page(&handle, "hud", "hud.html", [at.0, at.1, size.0, size.1], true)
                };
                if let Err(e) = open() { eprintln!("无法显示录屏提示：{e}"); hide_hud(&handle); }
            });
        }
        /// 在鼠标所在的屏幕上说一句话。正在录屏时不说，免得盖掉控制条。不能在主线程调用。
        pub fn note(app: &AppHandle, note: Note) {
            if capture::recording() { return flush_trash(); }
            if let Some(area) = screen_rect(app) { show_hud(app, Hud::Note(note), area); }
        }
        /// 收起录完的卡片和提示，不让它们挡住选区或被截进去；录制中的控制条不动。
        pub fn drop_card(app: &AppHandle) { if !matches!(*HUD.lock().unwrap(), None | Some(Hud::Recording)) { hide_hud(app); } }
        pub fn hide_hud(app: &AppHandle) {
            std::thread::spawn(flush_trash); // 提示没了，就不能再放回
            *HUD.lock().unwrap() = None;
            TURN.fetch_add(1, Relaxed);
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || crate::panel::put_away(&handle, "hud"));
        }
        /// 不能在主线程调用。
        pub fn hide_hud_and_wait(app: &AppHandle) {
            hide_hud(app);
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = app.run_on_main_thread(move || { let _ = tx.send(()); });
            let _ = rx.recv_timeout(std::time::Duration::from_secs(1));
        }
        /// 先只记下来，等“放回”的机会过去才真的移走。
        pub fn throw_away(app: &AppHandle, path: String, detail: &str) {
            flush_trash();
            *TRASH.lock().unwrap() = Some(path);
            note(app, Note { text: "已删除".into(), detail: detail.into(), undo: true, ..Default::default() });
        }
        /// 暂停或继续后，让控制条和边框一起变。
        pub fn refresh_hud(app: &AppHandle) {
            let Some(view) = hud_state() else { return };
            if let View::Recording { paused, .. } = &view { let _ = app.emit("rec-paused", *paused); }
            let _ = app.emit("hud", view);
        }

        #[tauri::command(async)]
        pub fn hud_state() -> Option<View> {
            let hud = HUD.lock().unwrap().clone()?;
            Some(match hud {
                Hud::Recording => {
                    let (elapsed, paused) = capture::progress()?;
                    View::Recording { elapsed, paused, hotkey: crate::hotkeys::label("record") }
                }
                Hud::Note(note) => View::Note(note),
                Hud::Done(done) => View::Card(card::view(&done)),
                Hud::Trouble(t) => View::Card(card::trouble_view(&t)),
            })
        }
        /// 完成卡片上的截图或录像
        pub fn card_done() -> Option<Arc<Done>> { match &*HUD.lock().unwrap() { Some(Hud::Done(done)) => Some(done.clone()), _ => None } }
        #[tauri::command]
        pub fn hud_ready(app: AppHandle, window: WebviewWindow) {
            let through = match &*HUD.lock().unwrap() { None => return, Some(Hud::Note(n)) => !n.undo, _ => false };
            let _ = window.set_ignore_cursor_events(through); // 只有一句话时不挡鼠标
            crate::panel::show_quietly(&app, "hud");
            if !through { card::watch(&app, hud_turn()); }
        }

        /// 录制中：stop、pause、resume、restart、discard。删除后：undo。卡片上的见 card.rs。
        #[tauri::command(async)]
        pub fn hud_act(app: AppHandle, action: String, to: Option<platform::Front>) -> Result<(), String> {
            let hud = HUD.lock().unwrap().clone();
            if let Some(Hud::Note(_)) = &hud {
                let back = if action == "undo" { TRASH.lock().unwrap().take() } else { None };
                match back {
                    Some(path) => note(&app, Note { text: "已放回".into(), detail: crate::store::short_path(&path), ..Default::default() }),
                    None => { hide_hud(&app); flush_trash(); }
                }
                return Ok(());
            }
            match hud {
                Some(Hud::Done(_) | Hud::Trouble(_)) if action == "close" => { hide_hud(&app); return Ok(()); }
                Some(Hud::Done(done)) => return card::act(&app, done, &action, to),
                Some(Hud::Trouble(t)) => return card::act_trouble(&app, t, &action),
                _ => {}
            }
            match action.as_str() {
                "stop" => capture::stop(&app),
                "pause" => capture::pause(&app, true),
                "resume" => capture::pause(&app, false),
                "restart" => capture::restart(&app),
                "discard" => capture::discard(&app),
                _ => {}
            }
            Ok(())
        }
    }
}

/// 把鼠标在窗口里的位置告诉网页，移出去时为空。窗口不接收键盘时，系统不保证把悬停送给网页，按钮不会变亮。
#[cfg(target_os = "macos")]
pub fn tell_mouse(app: &AppHandle, label: &str, last: &mut Option<(i32, i32)>) -> bool {
    let Some(window) = app.get_webview_window(label) else { return false };
    let spot = || { let k = window.scale_factor().ok()?; Some((window.outer_position().ok()?.to_logical::<f64>(k), window.inner_size().ok()?.to_logical::<f64>(k))) };
    let (Some((at, size)), Some((x, y))) = (spot(), platform::mouse()) else { return true };
    let (x, y) = (x - at.x, y - at.y);
    let now = (x >= 0.0 && y >= 0.0 && x < size.width && y < size.height).then_some((x as i32, y as i32));
    if now != *last { *last = now; let _ = tauri::Emitter::emit_to(app, label, "mouse", now); }
    true
}

/// 把图片贴在屏幕上，始终在最前。
/// at：贴在这个位置（全局坐标），不给就放在鼠标所在屏幕的中间。
pub fn float_image(app: &AppHandle, png: Vec<u8>, at: Option<Rect>) -> Result<(), String> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let label = format!("pin-{}", NEXT.fetch_add(1, Relaxed));
    let (w, h) = crate::platform::png_dimensions(&png);
    let (w, h) = (w as f64, h as f64);
    if w < 1.0 || h < 1.0 { return Err("图片无法读取".into()); }
    app.state::<Images>().0.lock().unwrap().insert(label.clone(), png);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let build = || -> Result<(), Box<dyn std::error::Error>> {
            let ([x, y, sw, sh], scale) = screen(&handle)?;
            // 按原始大小显示，太大时缩到屏幕的六成
            let fit = (1.0 / scale).min(sw * 0.6 / w).min(sh * 0.6 / h);
            let (w, h) = ((w * fit).max(40.0), (h * fit).max(40.0));
            // 放在鼠标所在的屏幕中间；贴了好几张时依次错开，不会完全盖住
            let step = (handle.webview_windows().keys().filter(|k| k.starts_with("pin-")).count() % 8) as f64 * 26.0;
            let ([w, h], [x, y]) = match at { Some(a) => ([a[2].max(40.0), a[3].max(40.0)], [a[0], a[1]]), None => ([w, h], [x + (sw - w) / 2.0 + step, y + (sh - h) / 2.0 + step]) };
            let window = WebviewWindowBuilder::new(&handle, &label, WebviewUrl::App("float.html".into()))
                .title("贴图") // record.rs 靠它认出贴图，留在截图和录像里
                .inner_size(w, h).position(x, y)
                .decorations(false).resizable(false).always_on_top(true).skip_taskbar(true)
                .focused(false).accept_first_mouse(true).build()?;
            #[cfg(target_os = "macos")]
            {
                let (app, label) = (handle.clone(), label.clone());
                std::thread::spawn(move || { let mut last = None; while tell_mouse(&app, &label, &mut last) { std::thread::sleep(std::time::Duration::from_millis(120)); } });
            }
            let label = label.clone();
            let app = handle.clone();
            window.on_window_event(move |e| if let tauri::WindowEvent::Destroyed = e {
                app.state::<Images>().0.lock().unwrap().remove(&label);
            });
            Ok(())
        };
        if let Err(e) = build() { eprintln!("无法贴图：{e}"); }
    }).map_err(|e| e.to_string())
}

/// 贴图或标注窗口里的图片
pub fn image_of(app: &AppHandle, label: &str) -> Option<Vec<u8>> { app.state::<Images>().0.lock().unwrap().get(label).cloned() }

#[tauri::command(async)]
pub fn window_image(window: WebviewWindow, images: State<Images>) -> Option<String> {
    images.0.lock().unwrap().get(window.label()).map(|png| data_url(png))
}

#[tauri::command]
pub fn float_scale(window: WebviewWindow, factor: f64) -> tauri::Result<()> {
    let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
    let factor = factor.clamp(0.5, 2.0);
    let (w, h) = (size.width * factor, size.height * factor);
    if w.min(h) < 40.0 || w.max(h) > 6000.0 { return Ok(()); }
    window.set_size(LogicalSize::new(w, h))
}

#[tauri::command]
pub fn float_close(window: WebviewWindow) -> tauri::Result<()> {
    if window.label().starts_with("pin-") { window.close()?; }
    Ok(())
}

/// 设置窗口用完即销毁，不常驻内存。
pub fn open_settings(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    #[cfg(target_os = "macos")]
    if !leave_picking(app) { return Ok(()); }
    app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window("settings") { let _ = window.set_focus(); return; }
        let built = WebviewWindowBuilder::new(&handle, "settings", WebviewUrl::App("settings.html".into()))
            .title("Deft 设置").inner_size(720.0, 540.0).resizable(false).minimizable(false).maximizable(false)
            .accept_first_mouse(true).focused(!crate::diag::ui_test()).center().build();
        match built {
            Ok(window) => {
                if !crate::diag::ui_test() { let _ = window.set_focus(); }
                let app = handle.clone();
                // 录入到一半就关窗口时，热键还处于停用状态
                window.on_window_event(move |e| if let tauri::WindowEvent::Destroyed = e { crate::hotkeys::register_all(&app); });
            }
            Err(e) => eprintln!("无法打开设置：{e}"),
        }
    }).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn settings_close(window: WebviewWindow) -> tauri::Result<()> { if window.label() == "settings" { window.close()?; } Ok(()) }

// ---- 标注 ----

/// 工具条需要的最小宽度，以及它占的高度（含图片四周留白）
const EDIT_MIN_WIDTH: f64 = 720.0;
const EDIT_EXTRA_HEIGHT: f64 = 80.0 + 20.0;

pub fn open_editor(app: &AppHandle, png: Vec<u8>) -> Result<(), String> {
    let (w, h) = platform::png_dimensions(&png);
    if w == 0 || h == 0 { return Err("图片无法读取".into()); }
    let label = {
        // 没有图片的就是空闲的，拿来再用
        let images = app.state::<Images>();
        let mut images = images.0.lock().unwrap();
        let label = (1..).map(|n| format!("edit-{n}")).find(|l| !images.contains_key(l)).unwrap_or_default();
        images.insert(label.clone(), png);
        label
    };
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let open = || -> Result<(), Box<dyn std::error::Error>> {
            let ([x, y, sw, sh], scale) = screen(&handle)?;
            let width = (w as f64 / scale + 32.0).max(EDIT_MIN_WIDTH).min(sw * 0.9);
            let height = (h as f64 / scale + EDIT_EXTRA_HEIGHT).max(240.0).min(sh * 0.85);
            open_page(&handle, &label, "edit.html", [x + (sw - width) / 2.0, y + (sh - height) / 2.0, width, height], false)
        };
        if let Err(e) = open() {
            handle.state::<Images>().0.lock().unwrap().remove(&label);
            crate::panel::show_message(&handle, &format!("无法打开标注：{e}"), true);
        }
    }).map_err(|e| e.to_string())
}

/// 图片画好后再显示，避免白屏一闪。
#[tauri::command]
pub fn edit_ready(app: AppHandle, window: WebviewWindow) {
    if app.state::<Images>().0.lock().unwrap().contains_key(window.label()) { crate::panel::show_panel(&app, window.label()); }
}

#[tauri::command]
pub fn edit_close(app: AppHandle, window: WebviewWindow) { close_editor(&app, window.label()); }

fn close_editor(app: &AppHandle, label: &str) {
    if !label.starts_with("edit-") { return; }
    let (handle, label) = (app.clone(), label.to_string());
    let _ = app.run_on_main_thread(move || {
        crate::panel::put_away(&handle, &label);
        handle.state::<Images>().0.lock().unwrap().remove(&label);
        // 重新加载成空白页，释放图片占的内存
        if let Some(window) = handle.get_webview_window(&label) { let _ = window.eval("location.reload()"); }
    });
}

fn png_body(request: &Request) -> Result<Vec<u8>, String> {
    match request.body() {
        InvokeBody::Raw(png) if platform::png_dimensions(png).0 > 0 => Ok(png.clone()),
        _ => Err("没有收到图片".into()),
    }
}

/// 复制标注后的图片，并另存一份；原图保留。
#[tauri::command(async)]
pub fn edit_done(app: AppHandle, window: WebviewWindow, request: Request<'_>) -> Result<(), String> {
    let png = png_body(&request)?;
    clipboard::write_image(&png)?;
    clipboard::remember(&app, ClipKind::Image, &png, Some(&platform::png_size(&png)), Some(clipboard::own("标注")));
    let path = capture::file(&app, "标注", "png").and_then(|p| std::fs::write(&p, &png).map(|_| p).map_err(|e| e.to_string()));
    #[cfg(windows)]
    path.map_err(|e| format!("已复制，但没有保存成文件：{e}"))?;
    close_editor(&app, window.label());
    #[cfg(target_os = "macos")]
    if let Some(area) = screen_rect(&app) { crate::card::shot(&app, png, capture::Kept { copied: Ok(()), path }, true, area); }
    Ok(())
}
/// 什么都没画就按完成：只复制，不再存一份一样的。
#[tauri::command(async)]
pub fn edit_copy(app: AppHandle, window: WebviewWindow, images: State<Images>) -> Result<(), String> {
    let png = images.0.lock().unwrap().get(window.label()).cloned().ok_or("图片已经不在了")?;
    clipboard::write_image(&png)?;
    close_editor(&app, window.label());
    tell_copied(&app);
    Ok(())
}
#[cfg(target_os = "macos")]
fn tell_copied(app: &AppHandle) { note(app, Note { text: "图片已复制，可以直接粘贴".into(), ..Default::default() }); }
#[cfg(windows)]
fn tell_copied(_: &AppHandle) {}

#[tauri::command(async)]
pub fn edit_float(app: AppHandle, window: WebviewWindow, request: Request<'_>) -> Result<(), String> {
    float_image(&app, png_body(&request)?, None)?;
    close_editor(&app, window.label());
    Ok(())
}

#[tauri::command(async)]
pub fn edit_ocr(app: AppHandle, request: Request<'_>) -> Result<String, String> { ocr::copy_text(&app, &png_body(&request)?) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_screen_under_the_mouse() {
        // 实际遇到的摆法：主屏幕 Retina，外接屏在它上方，左边还多出一截
        let screens = [[0.0, 0.0, 1440.0, 900.0], [-307.0, -1080.0, 1920.0, 1080.0]];
        let at = |x, y| nearest((x, y), &screens).unwrap();
        for p in [(0.0, 0.0), (740.0, 380.0), (1439.9, 899.9)] { assert_eq!(at(p.0, p.1), 0, "{p:?}"); }
        for p in [(-307.0, -1080.0), (-300.0, -10.0), (700.0, -900.0), (1600.0, -1.0), (700.0, -0.1)] { assert_eq!(at(p.0, p.1), 1, "{p:?}"); }
        assert_eq!(at(1500.0, 800.0), 0); // 两块屏幕都不在，取近的
        assert_eq!(nearest((0.0, 0.0), &[]), None);
    }
    #[test]
    fn card_keeps_clear_of_where_you_type() {
        let free = [0.0, 25.0, 1440.0, 800.0];
        let (right, left, top) = ((1104.0, 433.0), (0.0, 433.0), (1104.0, 25.0));
        assert_eq!(card_place(free, None), right);
        assert_eq!(card_place(free, Some([300.0, 100.0, 400.0, 60.0])), right);
        assert_eq!(card_place(free, Some([900.0, 700.0, 500.0, 90.0])), left); // 聊天窗口的输入框在右下
        assert_eq!(card_place(free, Some([0.0, 700.0, 1440.0, 90.0])), top); // 横贯屏幕下方
        assert_eq!(card_place(free, Some(free)), right); // 哪里都躲不开
    }
    #[test]
    fn hud_stays_out_of_the_recording_when_possible() {
        let screen = [0.0, 0.0, 1440.0, 900.0];
        let place = |area| hud::hud_place(area, screen);
        assert_eq!(place([300.0, 200.0, 600.0, 400.0]), (390.0, 590.0)); // 下方
        assert_eq!(place([300.0, 400.0, 600.0, 490.0]), (390.0, 314.0)); // 上方
        assert_eq!(place([0.0, 300.0, 100.0, 100.0]).0, -40.0); // 靠边：窗口多出的是透明边，看得见的部分离边 10
        assert_eq!(place([0.0, 30.0, 200.0, 868.0]).0, 164.0); // 太高：放右边
        assert_eq!(place([1240.0, 30.0, 200.0, 868.0]).0, 856.0); // 太高又靠右：放左边
        let (_, y) = place(screen); // 全屏：只能在里面
        assert!(y > 700.0 && y + 96.0 < 900.0);
        assert_eq!(hud::hud_place([-307.0, -1080.0, 1920.0, 300.0], [-307.0, -1080.0, 1920.0, 1080.0]), (443.0, -790.0)); // 外接屏
    }
}
