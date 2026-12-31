//! 动作坞。编号只在这里定义一次，两端共用。
use crate::store::{split_source, Excluded, Shared};
use crate::{clipboard, commands, ocr, overlay, panel, platform, settings, web};
use launcher_core::history::ClipKind;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action { Open, Reveal, CopyPath, Quit, Restart, Paste, Copy, Pin, Exclude, Delete, Float, Annotate, Ocr, Run, CopyFormula, CopyFile, Edit, SaveSnippet, Gif }
use Action::*;

// 顺序即编号，第一项是回车和单击的默认动作：内容（文本、图片、短语、计算结果）粘贴到刚才的地方，
// 东西（应用、文件、网页）打开。剪贴板各类型的前 4 个编号保持一致。界面只露出常用的几个，其余在“更多”里。
pub const APP: &[Action] = &[Open, Reveal, CopyPath];
/// 正在运行的应用多出两项，只有 macOS 会用到
pub const RUNNING_APP: &[Action] = &[Open, Reveal, CopyPath, Quit, Restart];
pub const FILE: &[Action] = &[Open, Reveal, CopyPath, CopyFile];
pub const CALC: &[Action] = &[Paste, Copy, CopyFormula];
pub const SNIPPET: &[Action] = &[Paste, Copy, Edit];
/// 截图文件夹里的图片、录像。顺序和完成卡片一致
pub const SHOT: &[Action] = &[Paste, Reveal, Open, Annotate, Copy, Float, Ocr, Delete];
pub const MOVIE: &[Action] = &[Paste, Reveal, Open, Gif, Copy, Delete];
/// 已经是 GIF 的
pub const GIF: &[Action] = &[Paste, Reveal, Open, Copy, Delete];
pub fn for_shot(path: &str) -> &'static [Action] {
    let path = path.to_lowercase();
    if path.ends_with(".png") { SHOT } else if path.ends_with(".gif") || cfg!(windows) { GIF } else { MOVIE } // 转 GIF 只有 macOS 能做
}
pub const WEB: &[Action] = &[Open];
pub const COMMAND: &[Action] = &[Run];
pub fn for_clip(kind: ClipKind, link: bool) -> &'static [Action] {
    match kind {
        ClipKind::Text if link => &[Paste, Copy, Pin, Delete, Open, SaveSnippet, Exclude],
        ClipKind::Text => &[Paste, Copy, Pin, Delete, SaveSnippet, Exclude],
        ClipKind::Image => &[Paste, Copy, Pin, Delete, Float, Annotate, Ocr, Exclude],
        ClipKind::File => &[Paste, Copy, Pin, Delete, Open, Reveal, Exclude],
    }
}

#[derive(Default, Serialize)]
pub struct Outcome {
    pub message: Option<String>,
    pub hidden: bool,
    /// 需要用户再按一次回车
    pub confirm: bool,
    /// 切换到哪个列表
    pub mode: Option<&'static str>,
    /// 还要用户填写的内容，填完带着 values 再执行一次
    pub fields: Vec<String>,
    /// 可以用 ⌘Z 撤销
    pub undo: bool,
}
impl Outcome {
    pub fn say(text: &str) -> Self { Self { message: Some(text.into()), ..Default::default() } }
    pub fn confirm(text: &str) -> Self { Self { confirm: true, ..Self::say(text) } }
    pub fn hidden() -> Self { Self { hidden: true, ..Default::default() } }
}

fn open(path: &str) -> Result<(), String> {
    if crate::diag::selftest() { println!("  [打开] {path}"); return Ok(()); }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| format!("无法打开：{e}"))
}
fn reveal(path: &str) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| format!("无法定位：{e}"))
}
/// 打开或定位会切走前台，不能再把焦点抢回原窗口。
fn done(app: &AppHandle, restore: bool) -> Result<Outcome, String> {
    if panel::is_pinned() { return Ok(Outcome::say("已完成")); }
    panel::hide(app, restore);
    Ok(Outcome::hidden())
}

pub type Values = Vec<(String, String)>;

pub fn run(app: &AppHandle, id: &str, action: Action, confirmed: bool, values: Option<Values>) -> Result<Outcome, String> {
    match id.split_once(':') {
        Some(("clip", n)) => return run_clip(app, n.parse().map_err(|_| "记录编号无效")?, action),
        Some(("snip", n)) => return run_snippet(app, id, n.parse().map_err(|_| "短语编号无效")?, action, values),
        Some(("file", path)) => return run_file(app, path, action),
        Some(("shot", path)) => return run_shot(app, path, action, confirmed),
        Some(("calc", text)) => {
            let a = launcher_core::calc::answer(text).ok_or("算式无效")?;
            clipboard::write_text(&if action == CopyFormula { format!("{} = {}", a.formula, a.display) } else { a.result })?;
            return if action == Paste { paste(app) } else { done(app, true) };
        }
        Some(("web", text)) => {
            let engine = app.state::<Shared>().lock().unwrap().settings.engine.clone();
            web::open(text, &engine)?;
            return done(app, false);
        }
        _ => {}
    }
    if action == Run {
        let out = commands::run(app, id, confirmed)?;
        if !out.confirm { app.state::<Shared>().lock().unwrap().use_item(id); }
        return Ok(out);
    }
    // 只允许操作扫描到的应用，界面不能传任意路径进来
    let path = {
        let store = app.state::<Shared>();
        let store = store.lock().unwrap();
        store.apps.iter().find(|i| i.id == id).ok_or("该项已不存在")?.target.clone()
    };
    match action {
        Open => open(&path)?,
        Reveal => reveal(&path)?,
        CopyPath => clipboard::write_text(&path)?,
        #[cfg(target_os = "macos")]
        Quit | Restart => {
            let pids = platform::quit_app(&path);
            if pids.is_empty() { return Err("这个应用没有在运行".into()); }
            // 有未保存的内容时，应用会自己弹窗询问，所以要等，但不强制结束
            if !platform::wait_exit(&pids, Duration::from_secs(if action == Restart { 15 } else { 3 })) {
                return Ok(Outcome::say("已请它退出，但它还没有关闭，可能在等你确认保存"));
            }
            if action == Quit { return Ok(Outcome::say("已退出")); }
            open(&path)?;
        }
        _ => return Err("此对象不支持该动作".into()),
    }
    app.state::<Shared>().lock().unwrap().use_item(id);
    done(app, action == CopyPath)
}

/// 只允许操作索引里的文件，界面不能传任意路径进来。
fn run_file(app: &AppHandle, path: &str, action: Action) -> Result<Outcome, String> {
    if app.state::<Shared>().lock().unwrap().files.find(path).is_none() { return Err("该文件已不在搜索范围内".into()); }
    if !std::path::Path::new(path).exists() { return Err("文件已被移走或删除".into()); }
    match action {
        Open => open(path)?,
        Reveal => reveal(path)?,
        CopyPath => clipboard::write_text(path)?,
        CopyFile => clipboard::write_files(vec![path.into()])?,
        _ => return Err("此对象不支持该动作".into()),
    }
    app.state::<Shared>().lock().unwrap().use_item(path);
    done(app, matches!(action, CopyPath | CopyFile))
}

/// 截图文件夹里的图片和录像。
fn run_shot(app: &AppHandle, path: &str, action: Action, confirmed: bool) -> Result<Outcome, String> {
    if !crate::capture::is_own(app, path) { return Err("文件已被移走或删除".into()); }
    let picture = path.to_lowercase().ends_with(".png");
    if !for_shot(path).contains(&action) { return Err("此对象不支持该动作".into()); }
    let read = || std::fs::read(path).map_err(|e| format!("无法读取：{e}"));
    match action {
        Open => { open(path)?; return done(app, false); }
        Reveal => { reveal(path)?; return done(app, false); }
        Delete => { platform::trash(path)?; return Ok(Outcome::say("已移到废纸篓，可以在那里放回")); }
        Float => { overlay::float_image(app, read()?, None)?; return done(app, true); }
        Annotate => { overlay::open_editor(app, read()?)?; return done(app, true); }
        Ocr => {
            let text = ocr::copy_text(app, &read()?)?;
            return Ok(Outcome::say(&if text.is_empty() { "没有识别到文字".into() } else { format!("已识别并复制 {} 个字", text.chars().count()) }));
        }
        #[cfg(target_os = "macos")]
        Gif => {
            let seconds = crate::record::length(path);
            if seconds > crate::card::GIF_EASY && seconds <= crate::card::GIF_LIMIT && !confirmed { return Ok(Outcome::confirm("录像超过 30 秒，GIF 会比较大，仍然要转吗？")); }
            crate::card::to_gif(app, path.into(), seconds)?;
            panel::hide(app, true); // 进度和结果都在屏幕角上，固定着的面板也要让开
            return Ok(Outcome::hidden());
        }
        #[cfg(not(target_os = "macos"))]
        Gif => { let _ = confirmed; return Err("此对象不支持该动作".into()); }
        _ if picture => clipboard::write_image(&read()?)?,
        _ => clipboard::write_files(vec![path.into()])?,
    }
    if action == Copy { done(app, true) } else { paste(app) }
}

fn run_snippet(app: &AppHandle, item: &str, id: u64, action: Action, values: Option<Values>) -> Result<Outcome, String> {
    use launcher_core::snippet::{fields, uses_clipboard};
    if action == Edit { settings::open(app, "snippets", Some(id), None)?; return Ok(Outcome::hidden()); }
    let body = {
        let shared = app.state::<Shared>();
        let store = shared.lock().unwrap();
        store.snippets.iter().find(|s| s.id == id).ok_or("这条短语已不存在")?.body.clone()
    };
    let missing = fields(&body);
    if values.is_none() && !missing.is_empty() { return Ok(Outcome { fields: missing, ..Default::default() }); }
    let clipboard = if uses_clipboard(&body) { clipboard::read_text() } else { String::new() };
    clipboard::write_text(&settings::expand(&body, &clipboard, &values.unwrap_or_default()))?;
    app.state::<Shared>().lock().unwrap().use_item(item);
    if action == Copy { done(app, true) } else { paste(app) }
}

/// 收起面板并粘贴。内容已经在剪贴板里，粘贴失败也不会丢。
fn paste(app: &AppHandle) -> Result<Outcome, String> {
    if crate::diag::selftest() { println!("  [粘贴]"); return Ok(Outcome::say("自测：不真的粘贴")); }
    if !platform::can_paste() {
        return Ok(Outcome::say("已复制，请按 ⌘V 粘贴。要自动粘贴，需要“辅助功能”权限"));
    }
    let mode = panel::mode();
    panel::hide_and_wait(app);
    let pasted = platform::paste();
    // 钉住时恢复面板；失败时也要恢复，否则用户看不到原因
    if pasted.is_err() || panel::is_pinned() {
        std::thread::sleep(Duration::from_millis(150)); // 等原应用收完按键
        panel::show(app, mode);
        std::thread::sleep(Duration::from_millis(150)); // 等界面重置完再显示提示
    }
    pasted?;
    Ok(Outcome { hidden: !panel::is_pinned(), ..Default::default() })
}

fn run_clip(app: &AppHandle, id: i64, action: Action) -> Result<Outcome, String> {
    let shared = app.state::<Shared>();
    let (entry, body) = {
        let mut store = shared.lock().unwrap();
        let clip = store.clips.iter().find(|c| c.entry.id == id).ok_or("该记录已不存在")?;
        let (entry, link) = (clip.entry.clone(), clip.is_link());
        if !for_clip(entry.kind, link).contains(&action) { return Err("此对象不支持该动作".into()); }
        let history = store.history.as_ref().ok_or("剪贴板历史未打开")?;
        let fail = |e: launcher_core::history::Error| e.to_string();
        match action {
            Pin => {
                history.set_pinned(id, !entry.pinned).map_err(fail)?;
                store.reload_clips()?;
                return Ok(Outcome::say(if entry.pinned { "已取消置顶" } else { "已置顶，不会过期" }));
            }
            Delete => {
                let body = history.body(id).ok(); // 内容已损坏的读不出来，照样能删，只是不能撤销
                history.delete(id).map_err(fail)?;
                store.reload_clips()?;
                store.deleted = body.map(|body| (entry, body));
                return Ok(Outcome { undo: store.deleted.is_some(), ..Outcome::say("已删除") });
            }
            Exclude => {
                let source = entry.source.as_deref().ok_or("不知道这条内容来自哪个应用")?;
                let (app_id, name) = split_source(source);
                if !store.settings.excluded.iter().any(|e| e.id == app_id) {
                    store.settings.excluded.push(Excluded { id: app_id.into(), name: name.into() });
                    store.save()?;
                }
                return Ok(Outcome::say(&format!("以后不再记录来自 {name} 的内容。可以在设置的“剪贴板”里撤销")));
            }
            _ => {}
        }
        let body = history.body(id).map_err(fail)?;
        if matches!(action, Paste | Copy) {
            history.touch(id, crate::store::now()).map_err(fail)?;
            store.reload_clips()?;
        }
        (entry, body)
    };
    let text = || String::from_utf8_lossy(&body).into_owned();
    match action {
        Float => { overlay::float_image(app, body, None)?; return done(app, true); }
        Annotate => { overlay::open_editor(app, body)?; return done(app, true); }
        Ocr => {
            let text = ocr::copy_text(app, &body)?;
            return Ok(Outcome::say(&if text.is_empty() { "没有识别到文字".into() } else { format!("已识别并复制 {} 个字", text.chars().count()) }));
        }
        Open if entry.kind == ClipKind::Text => { web::open(&text(), "")?; return done(app, false); }
        SaveSnippet => { settings::snippet_from_clip(app, entry.kind, text())?; return Ok(Outcome::hidden()); }
        Open => { open(text().lines().next().unwrap_or_default())?; return done(app, false); }
        Reveal => { reveal(text().lines().next().unwrap_or_default())?; return done(app, false); }
        _ => {}
    }
    match entry.kind {
        ClipKind::Text => clipboard::write_text(&text())?,
        ClipKind::Image => clipboard::write_image(&body)?,
        ClipKind::File => clipboard::write_files(text().lines().map(Into::into).collect())?,
    }
    if action == Copy { return done(app, true); }
    paste(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(target_os = "macos")]
    fn only_recordings_can_become_gifs() {
        assert!(for_shot("/图片/录屏 1.mov").contains(&Gif));
        assert!(!for_shot("/图片/录屏 1.GIF").contains(&Gif) && for_shot("/图片/录屏 1.GIF").contains(&Open));
        assert!(for_shot("/图片/截图 1.png").contains(&Annotate) && !for_shot("/图片/截图 1.png").contains(&Gif));
    }
}
