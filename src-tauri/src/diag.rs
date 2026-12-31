//! 第 0 步验证用的计时与自测。只记录耗时，不记录输入内容。
use crate::{panel, platform};
use launcher_core::search::{Item, Kind};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

const ROUNDS: usize = 20;

#[derive(Default)]
pub struct Diag {
    pressed_at: Mutex<Option<Instant>>,
    show: Mutex<Vec<f64>>,
    typing: Mutex<Vec<f64>>,
    not_ready: Mutex<u32>,
    /// 自测期间的真实按键与失焦次数，不为 0 则该轮结果不可信
    pub disturbed: AtomicU32,
    /// 自测期间用户真实按下热键的次数；自测时不响应，避免干扰计时
    pub hotkey_hits: AtomicU32,
    signal: Mutex<Option<Sender<()>>>,
}

impl Diag {
    pub fn pressed(&self) { *self.pressed_at.lock().unwrap() = Some(Instant::now()); }
    fn notify(&self) { if let Some(tx) = &*self.signal.lock().unwrap() { let _ = tx.send(()); } }
    fn report(&self) -> String {
        let line = |name: &str, data: &Mutex<Vec<f64>>| {
            let mut v = data.lock().unwrap().clone();
            if v.is_empty() { return format!("{name}：暂无数据"); }
            v.sort_by(f64::total_cmp);
            let at = |p: usize| v[(v.len() * p / 100).min(v.len() - 1)];
            format!("{name}：P50 {:.0}ms，P95 {:.0}ms，最大 {:.0}ms（{} 次）", at(50), at(95), v[v.len() - 1], v.len())
        };
        format!("热键：{}\n{}\n{}\n唤起后不能直接输入：{} 次",
            crate::hotkeys::report(),
            line("唤起到可输入", &self.show), line("按键到上屏", &self.typing), self.not_ready.lock().unwrap())
    }
}

#[tauri::command]
pub fn record(name: String, ms: f64, diag: State<Diag>) {
    match name.as_str() {
        "type" => push(&diag.typing, ms),
        "real-key" => { diag.disturbed.fetch_add(1, Relaxed); }
        _ => {}
    }
}

fn push(list: &Mutex<Vec<f64>>, ms: f64) {
    let mut list = list.lock().unwrap();
    if list.len() >= 1000 { list.remove(0); }
    list.push(ms);
}

#[tauri::command]
pub fn shown(app: AppHandle, ready: bool, diag: State<Diag>) {
    #[cfg(target_os = "macos")]
    crate::panel::fit_shadow(&app);
    if let Some(t) = diag.pressed_at.lock().unwrap().take() { push(&diag.show, t.elapsed().as_secs_f64() * 1e3); }
    if !ready { *diag.not_ready.lock().unwrap() += 1; }
    diag.notify();
    crate::apps::refresh_running(app);
}

#[tauri::command]
pub fn diag(diag: State<Diag>) -> String { diag.report() }

/// 数据放在指定的目录里，和用户的真实数据隔开。只设 PROTOOL_DATA_DIR 时，其余行为与正常使用完全一样，供真实键鼠测试用。
pub fn isolated() -> bool { selftest() || std::env::var_os("PROTOOL_DATA_DIR").is_some() }

pub fn selftest() -> bool { std::env::var_os("PROTOOL_SELFTEST").is_some() }

/// 录屏和标注的自测不读写真实剪贴板，用户可能正在用。真实键鼠测试用 PROTOOL_NO_CLIPBOARD 打开。
pub fn leave_clipboard_alone() -> bool {
    std::env::var_os("PROTOOL_NO_CLIPBOARD").is_some() ||
    std::env::var("PROTOOL_SELFTEST").is_ok_and(|v| v == "capture" || v == "screens" || v == "keys" || v == "edit" || v == "ui")
}

pub fn fake_items() -> Vec<Item> {
    let words = ["report", "Design", "budget", "index", "Main", "controller", "invoice", "photo"];
    (0..50_000usize)
        .map(|i| format!("{}-{}_{i}.txt", words[i % 8], words[i / 8 % 8]))
        .map(|t| Item::new(t.clone(), Kind::App, t, String::new(), None))
        .collect()
}

#[tauri::command]
pub fn ui_ready_selftest() -> String { std::env::var("PROTOOL_SELFTEST").unwrap_or_default() }

/// 界面加载完成。设了 PROTOOL_SELFTEST 时开始自测，结束后打印结果并退出。
#[tauri::command]
pub fn ui_ready(app: AppHandle, diag: State<Diag>) {
    if !selftest() { return; }
    let kind = std::env::var("PROTOOL_SELFTEST").unwrap_or_default();
    if kind == "clip" { std::thread::spawn(move || run_cliptest(app)); return; }
    if kind == "autostart" { test_autostart(&app); return; }
    if kind == "ui" { std::thread::spawn(move || run_uitest(app)); return; }
    #[cfg(target_os = "macos")]
    if kind == "edit" { std::thread::spawn(move || run_edittest(app)); return; }
    #[cfg(target_os = "macos")]
    if kind == "capture" { std::thread::spawn(move || run_capturetest(app)); return; }
    #[cfg(target_os = "macos")]
    if kind == "keys" { std::thread::spawn(move || run_keytest(app)); return; }
    #[cfg(target_os = "macos")]
    if kind == "screens" { std::thread::spawn(move || run_screentest(app)); return; }
    let (tx, rx) = channel();
    *diag.signal.lock().unwrap() = Some(tx);
    std::thread::spawn(move || run_selftest(app, rx));
}

/// 打开再关闭“登录时自动启动”，确认登录项写得对、删得掉。已经开着时不动它。
fn test_autostart(app: &AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    let auto = app.autolaunch();
    if auto.is_enabled().unwrap_or(true) { println!("已经开启，跳过"); return app.exit(0); }
    println!("开启: {:?} → {:?}", auto.enable(), auto.is_enabled());
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        for f in std::fs::read_dir(std::path::Path::new(&home).join("Library/LaunchAgents")).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().to_lowercase().contains("protool") { println!("{:?}\n{}", f.path(), std::fs::read_to_string(f.path()).unwrap_or_default()); }
        }
    }
    println!("关闭: {:?} → {:?}", auto.disable(), auto.is_enabled());
    app.exit(0);
}

pub fn ui_test() -> bool { std::env::var("PROTOOL_SELFTEST").is_ok_and(|v| v == "ui") }

/// 界面自测时，页面把自己的状态报回来。
#[tauri::command]
pub fn test_say(text: String) { if selftest() { println!("{text}"); } }

/// 用临时目录里的数据，把主要界面走一遍。每一步打印页面状态，并留出时间让外部脚本截图。
/// 不接收真实键盘，不写剪贴板，不打开其他应用。
fn run_uitest(app: AppHandle) {
    use crate::store::{now, Snippet};
    use launcher_core::history::ClipKind;
    use tauri::Manager;
    let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
    let dir = crate::data_dir(&app).unwrap();
    println!("enable: {:?}", crate::clipboard::enable(&app, true));
    {
        let shared = app.state::<crate::store::Shared>();
        let mut s = shared.lock().unwrap();
        s.apps = crate::apps::scan();
        s.settings.file_dirs = Some(vec![dir.join("docs").to_string_lossy().into_owned()]);
        for (i, id) in ["/Applications/Safari.app", "/System/Applications/TextEdit.app", "/System/Applications/Calculator.app"].iter().enumerate() { s.settings.usage.insert(id.to_string(), 9 - i as u32); }
        let _ = s.save_snippets(vec![
            Snippet { id: 1, keyword: "hello".into(), title: "客户问候".into(), body: "{input:姓名} 您好，今天是 {date:MM月dd日}。您的订单 {input:订单号} 已发货。".into() },
            Snippet { id: 2, keyword: "mail".into(), title: "示例邮箱".into(), body: "name@example.com".into() },
        ]);
        for t in ["发票抬头：示例科技有限公司", "明天下午三点在二楼会议室碰一下，带上上周的数据", "https://www.example.com/docs/guide", "#d97a06", "const total = items.reduce((a, b) => a + b.price, 0);\nconsole.log(total);"] {
            let _ = s.add_clip(ClipKind::Text, t.as_bytes(), None, Some("com.example\t示例应用"));
        }
        if let Ok(png) = std::fs::read(dir.join("test.png")) { let _ = s.add_clip(ClipKind::Image, &png, Some(&platform::png_size(&png)), Some("com.example\t截图")); }
        if let Some(h) = &s.history { let _ = h.add(ClipKind::Text, "十天前复制的内容".as_bytes(), None, None, now() - 10 * 86_400_000); }
        let _ = s.reload_clips();
        let pin = s.clips.iter().find(|c| c.entry.head.contains("发票")).map(|c| c.entry.id);
        if let (Some(h), Some(id)) = (&s.history, pin) { let _ = h.set_pinned(id, true); }
        let _ = s.reload_clips();
        println!("现在 {}", now() > 0);
    }
    crate::files::restart(&app);
    sleep(1500);
    let js = |label: &str, code: &str| { if let Some(w) = app.get_webview_window(label) { let _ = w.eval(code); } };
    const HELP: &str = "window.K=(key,o={})=>dispatchEvent(new KeyboardEvent('keydown',{key,code:/^[0-9]$/.test(key)?'Digit'+key:'',bubbles:true,cancelable:true,...o}));
        window.T=t=>{const i=document.getElementById('q');i.value=t;i.dispatchEvent(new Event('input',{bubbles:true}))};
        window.S=n=>{const t=(q,k=60)=>[...document.querySelectorAll(q)].map(e=>e.innerText.replace(/\\s+/g,' ').trim().slice(0,k));
          window.__TAURI_INTERNALS__.invoke('test_say',{text:n+'\\n  列表 '+JSON.stringify(t('#list h2, #list .row .title, #list .empty, .row.field',40).slice(0,14))+'\\n  选中 '+t('.row.on').join()+' | 动作 '+t('#dock').join('/')+'\\n  预览 '+t('#preview',140).join()+' | 图 '+[...document.querySelectorAll('#preview img, .thumb')].map(i=>i.naturalWidth).join()})};";
    js("main", HELP);
    panel::show(&app, panel::Mode::All);
    let step = |name: &str, code: &str, wait: u64| {
        js("main", code);
        sleep(wait);
        js("main", &format!("S('== {name}')"));
        sleep(150);
        println!("SHOT {name}");
        sleep(1300);
    };
    step("home", "", 1200);
    step("clear-needs-second-press", "T('清空剪贴板');setTimeout(()=>K('Enter'),250);setTimeout(()=>{K('Enter',{repeat:true});K('Enter',{repeat:true})},500)", 900);
    println!("按住回车后历史还在: {}", app.state::<crate::store::Shared>().lock().unwrap().clips.len());
    step("tab-keeps-text", "T('发票');K('Tab')", 600);
    step("home-again", "T('');K('Backspace')", 600);
    step("running-app", "T('访达')", 600);
    step("home-3", "T('')", 400);
    js("main", "document.getElementById('row-1').dispatchEvent(new MouseEvent('click',{detail:1,bubbles:true}))");
    step("app-click-selects", "", 400);
    js("main", "K('ArrowUp')");
    step("home-up-wraps", "K('ArrowUp')", 500);
    step("calc", "T('1280.5*3')", 700);
    step("calc-copy", "K('Enter')", 400);
    panel::show(&app, panel::Mode::All);
    sleep(600);
    step("unit", "T('10公里 英里')", 500);
    step("mixed", "T('report')", 900);
    step("web", "T('没有这种东西zz')", 500);
    step("web-open", "K('Enter')", 500);
    panel::show(&app, panel::Mode::File);
    step("files", "", 1200);
    step("files-pdf", "T('pdf 季度')", 1200);
    step("files-image", "T('');K('Tab');K('Tab')", 1000);
    let _ = std::fs::remove_file(dir.join("docs/会议记录.txt"));
    step("files-gone", "K('Tab',{shiftKey:true});K('Tab',{shiftKey:true});T('会议记录')", 700);
    step("files-gone-open", "K('Enter')", 500);
    panel::show(&app, panel::Mode::Clip);
    step("clips", "K('ArrowDown')", 1500);
    // M：模拟鼠标点第 n 行。右键只选中；双击只应出现一次 [粘贴]；下面点应用一行不应出现 [打开]
    js("main", "window.M=(n,...es)=>{const r=document.getElementById('row-'+n);for(const [t,detail] of es)r.dispatchEvent(new MouseEvent(t,{detail,bubbles:true,cancelable:true}))}");
    step("clips-right-click-selects", "M(3,['contextmenu',0])", 500);
    step("clips-click-pastes", "M(2,['click',1])", 700);
    step("clips-double-click-pastes-once", "M(2,['click',1],['click',2],['dblclick',2])", 700);
    step("clips-back", "K('ArrowUp',{metaKey:true})", 500);
    step("clips-delete-keeps-place", "K('ArrowDown');K('4',{altKey:true})", 700);
    step("clips-search-deep", "T('console')", 700);
    step("clips-hold", "T('');K('Meta',{metaKey:true})", 700);
    panel::show(&app, panel::Mode::All);
    sleep(600);
    step("snippets", "T(';')", 700);
    step("snippet-ask", "K('Enter')", 600);
    step("snippet-ask-2", "T('王小明');K('Enter')", 600);
    step("snippet-cancel", "K('Escape')", 600);
    step("snippet-paste", "K('Enter');setTimeout(()=>{T('王小明');K('Enter')},200);setTimeout(()=>{T('A-1024');K('Enter')},400)", 1200);
    step("keyword", "T('');K('Backspace');setTimeout(()=>T('mail'),200)", 800);
    let _ = crate::settings::open(&app, "", None, None);
    sleep(1800);
    println!("面板已收起: {}", !app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true)));
    const PAGE: &str = "window.P=n=>window.__TAURI_INTERNALS__.invoke('test_say',{text:'== '+n+'\\n  '+document.querySelector('#page').innerText.replace(/\\s+/g,' ').slice(0,420)+' | 提示 '+document.querySelector('#message').innerText})";
    js("settings", PAGE);
    for (i, name) in ["general", "keys", "clip", "capture", "snippets", "files-page"].iter().enumerate() {
        js("settings", &format!("document.querySelectorAll('#nav button')[{i}].click()"));
        sleep(500);
        js("settings", &format!("P('{name}')"));
        println!("SHOT set-{name}");
        sleep(1300);
    }
    let set = |name: &str, code: &str| { js("settings", code); sleep(900); js("settings", &format!("P('{name}')")); sleep(200); println!("SHOT {name}"); sleep(1300); };
    set("set-count-asks", "document.querySelectorAll('#nav button')[2].click();const c=document.querySelector('#set-keep_days');c.value='7';c.dispatchEvent(new Event('change'))");
    set("set-dark", "document.querySelectorAll('#nav button')[0].click();const d=document.querySelector('#set-theme');d.value='dark';d.dispatchEvent(new Event('change'))");
    set("set-snippet-new", "document.querySelectorAll('#nav button')[4].click();document.querySelector('.btn.main').click();const b=document.querySelector('#f-body');b.value='你好 {date}';b.dispatchEvent(new Event('input'));const w=document.querySelector('#f-keyword');w.value='hello';w.dispatchEvent(new Event('input'));document.querySelector('.bar .main').click()");
    set("set-snippet-saved", "const w2=document.querySelector('#f-keyword');w2.value='hi';w2.dispatchEvent(new Event('input'));document.querySelector('.bar .main').click()");
    js("settings", "dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))");
    sleep(600);
    println!("设置已关闭: {}", app.get_webview_window("settings").is_none());
    panel::show(&app, panel::Mode::All);
    step("dark-home", "", 1200);
    panel::show(&app, panel::Mode::Clip);
    step("dark-clips", "", 1300);
    app.exit(0);
}

#[tauri::command]
pub fn selftest_done(diag: State<Diag>) { diag.notify(); }

/// 记录 12 秒剪贴板，供外部脚本复制各种内容，最后打印历史。
fn run_cliptest(app: AppHandle) {
    use tauri::Manager;
    println!("enable: {:?}", crate::clipboard::enable(&app, true));
    std::thread::sleep(Duration::from_secs(12));
    for r in app.state::<crate::store::Shared>().lock().unwrap().search_clips("", None, 50) {
        println!("{}\t{}\t{}", r.kind, r.title, r.source);
    }
    app.exit(0);
}

/// 打开 PROTOOL_DATA_DIR/test.png，画一遍所有工具，识别文字后完成。
#[cfg(target_os = "macos")]
fn run_edittest(app: AppHandle) {
    use crate::{clipboard, ocr, overlay};
    use tauri::Manager;
    let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
    let js = |code: &str| {
        let label = app.webview_windows().into_keys().find(|k| k.starts_with("edit-")).unwrap_or_default();
        app.get_webview_window(&label).map(|w| w.eval(code).is_ok())
    };
    // 标注窗口用完只隐藏，所以数看得见的
    let editors = || app.webview_windows().iter().filter(|(k, w)| k.starts_with("edit-") && w.is_visible().unwrap_or(false)).count();
    let png = std::fs::read(crate::data_dir(&app).unwrap().join("test.png")).unwrap();
    println!("enable: {:?}", clipboard::enable(&app, true));
    println!("直接识别: {:?}", ocr::recognize(&png));

    println!("打开: {:?}", overlay::open_editor(&app, png.clone()));
    sleep(2000);
    js("window.k=(key,o={})=>dispatchEvent(new KeyboardEvent('keydown',{key,...o}));
        window.drag=(a,b,c,d)=>{const r=canvas.getBoundingClientRect(),e=(t,x,y)=>canvas.dispatchEvent(new MouseEvent(t,{clientX:r.left+r.width*x,clientY:r.top+r.height*y,bubbles:true,cancelable:true}));e('mousedown',a,b);e('mousemove',(a+c)/2,(b+d)/2);e('mousemove',c,d);e('mouseup',c,d)};
        k('r');drag(.04,.08,.6,.32); k('a');k('4');drag(.9,.9,.62,.3); k('d');k('3');drag(.7,.1,.95,.2);
        k('m');drag(.03,.38,.5,.62); k('1');drag(.6,.6,.9,.9);k('z',{metaKey:true});
        k('t');drag(.1,.75,.1,.75);");
    sleep(300);
    js("const b=document.querySelector('#stage input');b.value='标注文字 OK';b.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));k('o')");
    sleep(3000);
    js("k('Enter')");
    sleep(2000);
    println!("完成后窗口数: {}", editors());

    let _ = overlay::open_editor(&app, png);
    sleep(1500);
    let opened = editors();
    js("dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))");
    sleep(800);
    println!("再次打开 {opened} → 按 Esc 后 {}", editors());
    for r in app.state::<crate::store::Shared>().lock().unwrap().search_clips("", None, 9) { println!("{}\t{}\t{}", r.kind, r.title, r.source); }
    app.exit(0);
}

/// 模拟拖出选区、倒数、录 3 秒、暂停、停止、取消选区、贴图、关闭贴图。
#[cfg(target_os = "macos")]
fn run_capturetest(app: AppHandle) {
    use crate::{capture, clipboard, overlay};
    use tauri::Manager;
    let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
    let js = |label: &str, code: &str| app.get_webview_window(label).map(|w| w.eval(code).is_ok());
    let region = || app.get_webview_window("region").is_some_and(|w| w.is_visible().unwrap_or(false));
    let floats = || app.webview_windows().keys().filter(|k| k.starts_with("pin-")).count();
    println!("enable: {:?}", clipboard::enable(&app, true));

    let hud = || app.get_webview_window("hud").is_some_and(|w| w.is_visible().unwrap_or(false));
    let press = |key: &str| js("region", &format!("dispatchEvent(new KeyboardEvent('keydown',{{key:'{key}'}}))"));
    println!("pick: {:?}", capture::record_area(&app));
    sleep(1500);
    println!("drag: {:?}", js("region", "for (const [t,x,y] of [['mousedown',50,60],['mousemove',250,210],['mouseup',250,210]]) document.body.dispatchEvent(new MouseEvent(t,{clientX:x,clientY:y,bubbles:true}))"));
    sleep(300);
    println!("选好后还没开始录: {}", !capture::recording() && region());
    press("Enter"); // 开始倒数
    sleep(1200);
    println!("倒数中还没开始录: {}", !capture::recording() && region());
    press("Enter"); // 跳过倒数
    sleep(2500);
    println!("recording: {}，边框: {}，控制条: {}，进度: {:?}", capture::recording(), region(), hud(), capture::progress());
    capture::pause(&app, true);
    let paused = capture::progress();
    sleep(1500);
    println!("暂停后不走字: {}", paused.is_some() && paused == capture::progress());
    capture::pause(&app, false);
    sleep(1000);
    println!("再按一次录屏键: {:?}", capture::record_area(&app));
    sleep(2500);
    println!("stopped: {}，边框已收: {}，卡片: {}", !capture::recording(), !region(), hud());
    js("hud", "window.__TAURI_INTERNALS__.invoke('test_say',{text:'录屏卡片: '+document.body.innerText.replace(/\\s+/g,' ')+' | 粘贴按钮 '+document.querySelectorAll('#main button').length})");
    sleep(300);

    let _ = capture::record_area(&app);
    sleep(1500);
    press("Escape");
    sleep(800);
    println!("取消后未录: {}，窗口已关: {}", !capture::recording(), !region());

    println!("制作 GIF: {:?}", capture::make_gif(&app));
    sleep(1500);
    js("region", "for (const [t,x,y] of [['mousedown',50,60],['mousemove',250,210],['mouseup',250,210]]) document.body.dispatchEvent(new MouseEvent(t,{clientX:x,clientY:y,bubbles:true}))");
    sleep(300);
    press("Enter");
    sleep(1200);
    press("Enter");
    sleep(2500);
    capture::stop(&app);
    let gifs = || capture::recent(&capture::folder(&app).unwrap(), "", 9).into_iter().filter(|r| r.0.ends_with(".gif")).count();
    for _ in 0..40 { if gifs() > 0 { break; } sleep(250); }
    sleep(1000);
    println!("制作 GIF：录完直接转好 {}，卡片 {}", gifs() == 1, hud());

    // 截图框好后改为录屏：同一个窗口收起又打开，录的是框好的那一块
    for turn in 1..=2 {
        println!("截图: {:?}", capture::shoot(&app, capture::Shot::Area));
        sleep(2500);
        js("region", "for (const [t,x,y] of [['mousedown',50,60],['mousemove',250,210],['mouseup',250,210]]) document.body.dispatchEvent(new MouseEvent(t,{clientX:x,clientY:y,bubbles:true}))");
        sleep(400);
        press("v");
        sleep(1500);
        let counting = overlay::picking() && region() && !capture::recording();
        press("Enter"); // 跳过倒数
        sleep(2500);
        println!("改为录屏 {turn}：先倒数 {counting}，录制中 {}，边框 {}，控制条 {}", capture::recording(), region(), hud());
        capture::stop(&app);
        sleep(2500);
        let made = capture::recent(&capture::folder(&app).unwrap(), "录屏", 1);
        println!("改为录屏 {turn}：已停止 {}，边框已收 {}，时长 {:.1}", !capture::recording(), !region(), made.first().map_or(0.0, |r| crate::record::length(&r.0)));
    }

    let png = platform::icon_png("/System/Applications/Calculator.app", 64.0).unwrap_or_default();
    println!("图标 {} 贴图: {:?}", platform::png_size(&png), overlay::float_image(&app, png, None));
    sleep(1500);
    let shown = floats();
    let label = app.webview_windows().into_keys().find(|k| k.starts_with("pin-")).unwrap_or_default();
    js(&label, "const i = document.getElementById('img'); if (i.naturalWidth > 0) i.dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))");
    sleep(800);
    let calc = "/System/Applications/Calculator.app";
    println!("应用信息: {:?}", platform::app_info(calc));
    if platform::is_running(calc) { println!("计算器正在使用，跳过退出测试"); } else {
        let _ = tauri_plugin_opener::open_path(calc, None::<&str>);
        sleep(2500);
        let pids = platform::quit_app(calc);
        println!("退出计算器: {} 个进程，已退出: {}，再次退出: {:?}", pids.len(), platform::wait_exit(&pids, Duration::from_secs(5)), platform::quit_app(calc));
    }
    println!("全屏截图: {:?}", capture::shoot(&app, capture::Shot::Full));
    sleep(6000);
    println!("贴图窗口: {shown} → 双击后 {}", floats());
    for r in app.state::<crate::store::Shared>().lock().unwrap().search_clips("", None, 9) { println!("{}\t{}\t{}", r.kind, r.title, r.source); }
    app.exit(0);
}

/// 在每块屏幕上各划一次区域，录屏和截图都做。先贴一张纯色的图，再看录到、截到的是不是它，位置错一点都会露馅。
#[cfg(target_os = "macos")]
/// 真实的按键通道：按键交给窗口，由窗口转给当前接收键盘的那一层。只发给自己的窗口，不经过系统。
#[cfg(target_os = "macos")]
fn press_escape(app: &AppHandle, label: &'static str) {
    use tauri::Manager;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(ptr) = handle.get_webview_window(label).and_then(|w| w.ns_window().ok()) else { return };
        let window = unsafe { &*(ptr as *const objc2_app_kit::NSWindow) };
        let esc = objc2_foundation::NSString::from_str("\u{1b}");
        for kind in [objc2_app_kit::NSEventType::KeyDown, objc2_app_kit::NSEventType::KeyUp] {
            let event = objc2_app_kit::NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, objc2_foundation::NSPoint::new(0.0, 0.0), objc2_app_kit::NSEventModifierFlags::empty(), 0.0, window.windowNumber(), None, &esc, &esc, false, 53);
            if let Some(event) = event { window.sendEvent(&event); }
        }
    });
}
/// 各种打开方式下，按一次 Esc 都要能关掉。
#[cfg(target_os = "macos")]
fn run_keytest(app: AppHandle) {
    use crate::{capture, overlay};
    use tauri::Manager;
    let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
    let shown = |label: &str| app.get_webview_window(label).is_some_and(|w| w.is_visible().unwrap_or(false));
    let pretend = |[x, y, w, h]: overlay::Rect| *platform::PRETEND.lock().unwrap() = Some((x + w * 0.8, y + h * 0.12));
    let (tx, rx) = channel();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || { let _ = tx.send(overlay::monitors(&handle).unwrap_or_default()); });
    let screens: Vec<_> = rx.recv().unwrap_or_default().into_iter().map(|m| m.0).collect();
    let mut bad = 0;
    let mut check = |what: String, label: &'static str| {
        let open = shown(label);
        press_escape(&app, label);
        sleep(500);
        let ok = open && !shown(label);
        if !ok { bad += 1; if label == "region" { overlay::close_region(&app); } else { panel::hide_and_wait(&app); } sleep(300); }
        println!("  {} {what}{}", if ok { "通过" } else { "失败" }, if open { "" } else { "（没有打开）" });
    };
    for (n, &s) in screens.iter().enumerate() {
        let open = |shot: bool| { let _ = if shot { capture::shoot(&app, capture::Shot::Area).map(|_| ()) } else { capture::record_area(&app).map(|_| ()) }; };
        for shot in [true, false] {
            let name = if shot { "截图" } else { "录屏" };
            pretend(s);
            open(shot);
            sleep(if n == 0 && shot { 2500 } else { 1100 }); // 第一次要新建窗口
            check(format!("屏幕 {}：{name}打开后按 Esc", n + 1), "region");
            if let Some(&o) = screens.iter().find(|o| **o != s) {
                pretend(o);
                open(shot);
                sleep(1100);
                pretend(s);
                sleep(1100);
                check(format!("屏幕 {}：{name}从另一块屏幕移过来后按 Esc", n + 1), "region");
            }
        }
        pretend(s);
        if n == 0 { // 新的数据目录会先出引导页，关掉它
            panel::show(&app, panel::Mode::All);
            sleep(900);
            if let Some(w) = app.get_webview_window("main") { let _ = w.eval("dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))"); }
            sleep(500);
            panel::hide_and_wait(&app);
            sleep(300);
        }
        panel::show(&app, panel::Mode::All);
        sleep(500);
        check(format!("屏幕 {}：主面板按 Esc", n + 1), "main");
        panel::show(&app, panel::Mode::All);
        sleep(400);
        panel::show(&app, panel::Mode::Clip);
        sleep(400);
        check(format!("屏幕 {}：主面板开着时再切到剪贴板，按 Esc", n + 1), "main");
    }
    if screens.is_empty() { println!("没有可用的屏幕，可能休眠了：什么都没测"); return app.exit(1); }
    println!("失败 {bad} 项");
    app.exit(if bad == 0 { 0 } else { 1 });
}
#[cfg(target_os = "macos")]
fn run_screentest(app: AppHandle) {
    use crate::{capture, overlay};
    use tauri::Manager;
    let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
    let js = |code: &str| { if let Some(w) = app.get_webview_window("region") { let _ = w.eval(code); } };
    let pretend = |[x, y, w, h]: overlay::Rect, dx: f64, dy: f64| *platform::PRETEND.lock().unwrap() = Some((x + w * dx, y + h * dy));
    let region = || app.get_webview_window("region").filter(|w| w.is_visible().unwrap_or(false)).and_then(|w| {
        let k = w.scale_factor().ok()?;
        let (p, s) = (w.outer_position().ok()?.to_logical::<f64>(k), w.inner_size().ok()?.to_logical::<f64>(k));
        Some([p.x, p.y, s.width, s.height])
    });
    let panel_at = || app.get_webview_window("main").and_then(|w| { let k = w.scale_factor().ok()?; let p = w.outer_position().ok()?.to_logical::<f64>(k); Some((p.x, p.y)) });
    let within = |(x, y): (f64, f64), s: overlay::Rect| x >= s[0] && x < s[0] + s[2] && y >= s[1] && y < s[1] + s[3];
    let newest = |ext: &str| capture::recent(&capture::folder(&app).unwrap(), "", 50).into_iter().map(|r| r.0).find(|p| p.ends_with(ext));
    // 四角往里一点和正中都要是这个颜色
    let is_color = |png: &[u8], red: bool| image::load_from_memory(png).is_ok_and(|i| {
        let i = i.into_rgb8();
        let at = |x: f64, y: f64| i.get_pixel((i.width() as f64 * x) as u32, (i.height() as f64 * y) as u32).0;
        println!("  [{}×{}，正中 {:?}，左 {:?}，右 {:?}]", i.width(), i.height(), at(0.5, 0.5), at(0.12, 0.5), at(0.88, 0.5)); // 失败时看得出截到了什么
        [(0.12, 0.5), (0.5, 0.5), (0.88, 0.5), (0.5, 0.15), (0.5, 0.85)].iter().all(|(x, y)| {
            let p = i.get_pixel((i.width() as f64 * x) as u32, (i.height() as f64 * y) as u32).0;
            let (yes, no) = if red { (p[0], p[2]) } else { (p[2], p[0]) };
            yes > 150 && no < 110
        })
    });
    let (tx, rx) = channel();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || { let _ = tx.send((overlay::monitors(&handle).unwrap_or_default(), overlay::screen(&handle).map(|s| s.0).ok())); });
    let (screens, here) = rx.recv().unwrap_or_default();
    println!("鼠标 {:?} 在屏幕 {:?}", platform::mouse(), here);
    let mut bad = 0;
    let mut check = |what: String, ok: bool| { if !ok { bad += 1; } println!("  {} {what}", if ok { "通过" } else { "失败" }); };
    for (n, &(s, _, scale)) in screens.iter().enumerate() {
        println!("== 屏幕 {} {s:?} 缩放 {scale}", n + 1);
        let red = n % 2 == 0;
        let mut png = std::io::Cursor::new(Vec::new());
        let _ = image::RgbaImage::from_pixel(480, 320, image::Rgba(if red { [230, 20, 20, 255] } else { [20, 20, 230, 255] })).write_to(&mut png, image::ImageFormat::Png);
        let pin = [(s[0] + s[2] * 0.2).round(), (s[1] + s[3] * 0.25).round(), 240.0, 160.0];
        let _ = overlay::float_image(&app, png.into_inner(), Some(pin));
        let [x, y] = [pin[0] - s[0], pin[1] - s[1]];
        let drag = format!("for (const [t,x,y] of [['mousedown',{x},{y}],['mousemove',{},{}],['mouseup',{},{}]]) document.body.dispatchEvent(new MouseEvent(t,{{clientX:x,clientY:y,bubbles:true}}))", x + 240.0, y + 160.0, x + 240.0, y + 160.0);
        let enter = "dispatchEvent(new KeyboardEvent('keydown',{key:'Enter'}))";

        pretend(s, 0.8, 0.12);
        panel::show(&app, panel::Mode::All);
        sleep(700);
        check("主面板出现在这块屏幕".into(), panel_at().is_some_and(|p| within(p, s)));
        panel::hide_and_wait(&app);

        // 有别的屏幕时，先在那边打开，再把鼠标移过来
        let other = screens.iter().map(|m| m.0).find(|o| *o != s);
        if let Some(o) = other { pretend(o, 0.8, 0.12); }
        let _ = capture::record_area(&app);
        sleep(1300);
        if let Some(o) = other {
            check(format!("录屏：先出现在另一块屏幕 {:?}", region()), region() == Some(o));
            pretend(s, 0.8, 0.12);
            sleep(1300);
        }
        check(format!("录屏：选区盖住这块屏幕 {:?}", region()), region() == Some(s));
        js(&drag);
        sleep(200);
        js(enter); // 开始倒数
        sleep(300);
        js(enter); // 跳过倒数
        sleep(2600);
        check("录屏：正在录".into(), capture::recording());
        capture::stop(&app);
        sleep(1800);
        check("录屏：录到的是划的那块".into(), newest(".mov").and_then(|p| platform::thumbnail(&p, 320.0)).is_some_and(|p| is_color(&p, red)));

        // 卡片上点“转成 GIF”
        let mov = newest(".mov");
        let started = overlay::card_done().map(|d| crate::card::act(&app, d, "gif", None));
        for _ in 0..40 { sleep(250); if newest(".gif").is_some_and(|g| overlay::card_done().is_some_and(|d| d.file() == Some(&g))) { break; } }
        let gif = newest(".gif");
        check(format!("GIF：转好并出了卡片 {started:?}"), gif.is_some() && overlay::card_done().is_some_and(|d| d.file() == gif.as_deref()));
        check("GIF：和录像同名，录像还在".into(), gif.as_ref().zip(mov.as_ref()).is_some_and(|(g, m)| g.trim_end_matches(".gif") == m.trim_end_matches(".mov")));
        check("GIF：画面颜色对".into(), gif.as_ref().and_then(|p| platform::thumbnail(&p, 320.0)).is_some_and(|p| is_color(&p, red)));

        // “最近截图与录屏”里的旧录像也能转
        if let (Some(m), Some(g)) = (&mov, &gif) {
            let _ = std::fs::remove_file(g);
            let ran = crate::actions::run(&app, &format!("shot:{m}"), crate::actions::Action::Gif, false, None).map(|o| o.hidden);
            for _ in 0..40 { sleep(250); if std::path::Path::new(g).exists() && overlay::card_done().is_some_and(|d| d.file() == Some(g)) { break; } }
            check(format!("列表里的旧录像转成 GIF {ran:?}"), ran == Ok(true) && std::path::Path::new(g).exists());
        }

        let _ = capture::shoot(&app, capture::Shot::Area);
        sleep(1600);
        check(format!("截图：选区盖住这块屏幕 {:?}", region()), region() == Some(s));
        js(&drag);
        sleep(300);
        js(enter);
        sleep(1200);
        let shot = newest(".png").and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
        check(format!("截图：截到的是划的那块，{}", platform::png_size(&shot)), is_color(&shot, red) && platform::png_dimensions(&shot) == ((240.0 * scale) as u32, (160.0 * scale) as u32));
    }
    if screens.is_empty() { println!("没有可用的屏幕，可能休眠了：什么都没测"); return app.exit(1); }
    println!("{} 块屏幕，失败 {bad} 项", screens.len());
    app.exit(0);
}

fn run_selftest(app: AppHandle, rx: Receiver<()>) {
    use tauri::Manager;
    std::thread::sleep(Duration::from_secs(2)); // 等 5 万条数据入库
    let wait = |rx: &Receiver<()>| rx.recv_timeout(Duration::from_secs(10)).is_ok();
    let me = std::process::id() as i64;
    let (mut stolen, mut lost, mut timeouts) = (0, 0, 0);
    for _ in 0..ROUNDS {
        let before = platform::frontmost_pid();
        panel::show(&app, panel::Mode::All);
        if !wait(&rx) { timeouts += 1; }
        if platform::frontmost_pid() == me { stolen += 1; }
        panel::hide_and_wait(&app);
        std::thread::sleep(Duration::from_millis(150));
        if platform::frontmost_pid() != before { lost += 1; }
    }
    panel::show(&app, panel::Mode::All);
    let _ = wait(&rx);
    let _ = app.emit("selftest-type", ());
    if !wait(&rx) { timeouts += 1; }
    panel::hide_and_wait(&app);
    println!("{}\n自测期间按下热键：{} 次", app.state::<Diag>().report(), app.state::<Diag>().hotkey_hits.load(Relaxed));
    println!("唤起时原应用失去活动状态：{stolen}/{ROUNDS}（Windows 上属正常）");
    println!("收起后原应用未恢复：{lost}/{ROUNDS}\n超时：{timeouts}\n外部干扰（真实按键或失焦）：{}", app.state::<Diag>().disturbed.load(Relaxed));
    std::thread::sleep(Duration::from_secs(5)); // 留时间测隐藏状态的内存
    app.exit(0);
}

pub fn fake_files() -> Vec<launcher_core::files::File> {
    fake_items().into_iter().map(|i| launcher_core::files::File::new(format!("/tmp/{}", i.title), i.title, false, 0)).collect()
}
