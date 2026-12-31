//! 面板自带的命令。
use crate::actions::Outcome;
use crate::capture::Shot;
use crate::store::{Shared, Store};
use crate::{capture, clipboard, hotkeys, panel, settings};
use launcher_core::search::{Item, Kind};
use tauri::{AppHandle, Manager};

/// 没有输入时也列出来的命令；其余的要搜才出现，免得列表太长。
/// 还没开启记录时，“剪贴板历史”里第一项就是开启；设置在右上角。
pub fn on_home(id: &str) -> bool {
    ["rec_stop", "clips", "clip_unlock", "clip_reset", "clip_resume", "files", "snippets", "shot", "rec_area", "gif", "shots"].contains(&id)
}

/// 随当前状态变化：例如正在录屏时只出现“停止录屏”。
pub fn list(store: &Store) -> Vec<Item> {
    let mut out = Vec::new();
    // alias：别的叫法，也能搜到
    let mut add = |id: &str, title: &str, alias: &str, hotkey: &str| {
        out.push(Item::new(id.into(), Kind::Command, title.into(), hotkey.into(), Some(alias).filter(|a| !a.is_empty())));
    };
    let (s, mac) = (&store.settings, cfg!(target_os = "macos"));
    if capture::recording() { add("rec_stop", "停止录屏", "", &hotkeys::label("record")); }
    add("clips", "剪贴板历史", "剪切板 粘贴", &hotkeys::label("clips"));
    if s.clip_enabled && store.history.is_none() {
        add("clip_unlock", "重新打开剪贴板历史", "", "");
        add("clip_reset", "清空并重建剪贴板历史", "", "");
    } else if !s.clip_enabled {
        add("clip_on", "开始记录剪贴板", "剪切板", "");
    } else {
        if s.clip_paused { add("clip_resume", "继续记录剪贴板", "", ""); } else { add("clip_pause", "暂停记录剪贴板", "", ""); }
        add("clip_clear", "清空剪贴板历史", "", "");
    }
    add("files", "搜索文件", "文档 查找 file", &hotkeys::label("files"));
    if s.file_dirs.is_none() { add("files_on", "启用文件搜索", "文档 查找", ""); }
    add("snippets", "短语", "snippet 常用语 模板", "");
    add("snippet_new", "新建短语", "snippet 常用语 模板", "");
    add("shot", "截图", "截屏 标注", &hotkeys::label("shot"));
    if mac { add("shot_full", "截取全屏", "全屏截图 标注", ""); add("shot_text", "识别屏幕文字", "截图 ocr", &hotkeys::label("text")); }
    if !capture::recording() {
        add("rec_area", "录屏", "录制选区", &hotkeys::label("record"));
        if mac { add("rec_full", "录制全屏", "全屏录屏", ""); add("gif", "制作 GIF", "动图 录屏 转成", ""); }
    }
    if mac { add("shots", "最近截图与录屏", "截屏 录像 图片 gif 动图", ""); }
    add("shot_dir", "打开截图文件夹", "录屏 录像", "");
    add("guide", "新手指引", "教程 帮助 引导 怎么用 help", "");
    add("settings", "设置", "快捷键 偏好 开机启动", if mac { "⌘," } else { "Ctrl+," });
    add("quit", "退出 Deft", "关闭 quit protool", "");
    out
}

pub fn run(app: &AppHandle, id: &str, confirmed: bool) -> Result<Outcome, String> {
    let store = app.state::<Shared>();
    match id {
        "clips" => return Ok(Outcome { mode: Some("clip"), ..Default::default() }),
        "files" => return Ok(Outcome { mode: Some("file"), ..Default::default() }),
        "snippets" => return Ok(Outcome { mode: Some("snip"), ..Default::default() }),
        "shots" => return Ok(Outcome { mode: Some("shot"), ..Default::default() }),
        "guide" => return Ok(Outcome { mode: Some("guide"), ..Default::default() }),
        "files_on" => {
            settings::enable_files(app)?;
            return Ok(Outcome { mode: Some("file"), ..Outcome::say("正在建立索引。系统可能会询问是否允许访问桌面、文稿和下载，请选“允许”") });
        }
        "snippet_new" => { settings::open(app, "snippets", Some(0), None)?; return Ok(Outcome::hidden()); }
        "quit" if !confirmed => return Ok(Outcome::confirm("退出后，快捷键和剪贴板记录都会停止")),
        "quit" => { app.exit(0); return Ok(Outcome::hidden()); }
        "shot" => { capture::shoot(app, Shot::Area)?; return Ok(Outcome::hidden()); }
        "shot_full" => { capture::shoot(app, Shot::Full)?; return Ok(Outcome::hidden()); }
        "shot_text" => { capture::shoot(app, Shot::Text)?; return Ok(Outcome::hidden()); }
        "rec_area" => { capture::record_area(app)?; return Ok(Outcome::hidden()); }
        #[cfg(target_os = "macos")]
        "gif" => { capture::make_gif(app)?; return Ok(Outcome::hidden()); }
        "rec_full" => { capture::record_full(app)?; return Ok(Outcome::hidden()); }
        "rec_stop" => { capture::stop(app); panel::hide(app, true); return Ok(Outcome::hidden()); }
        "shot_dir" => {
            let dir = capture::folder(app)?;
            tauri_plugin_opener::open_path(dir, None::<&str>).map_err(|e| format!("无法打开：{e}"))?;
            panel::hide(app, false);
            return Ok(Outcome::hidden());
        }
        "clip_undo" => { store.lock().unwrap().undelete()?; return Ok(Outcome::say("已恢复")); }
        "settings" => { settings::open(app, "", None, None)?; return Ok(Outcome::hidden()); }
        "clip_reset" if !confirmed => return Ok(Outcome::confirm("旧历史将永久删除，包括置顶项")),
        "clip_clear" if !confirmed => return Ok(Outcome::confirm("未置顶的记录将永久删除")),
        "clip_reset" => clipboard::reset(app)?,
        "clip_on" | "clip_unlock" => clipboard::enable(app, true)?,
        "clip_clear" => {
            let mut store = store.lock().unwrap();
            if let Some(h) = &store.history { h.clear().map_err(|e| e.to_string())?; }
            store.deleted = None;
            store.reload_clips()?;
            return Ok(Outcome::say("已清空"));
        }
        "clip_pause" | "clip_resume" => {
            let mut store = store.lock().unwrap();
            store.settings.clip_paused = id == "clip_pause";
            store.save()?;
            return Ok(Outcome::say(if id == "clip_pause" { "已暂停记录" } else { "已继续记录" }));
        }
        _ => return Err("未知操作".into()),
    }
    Ok(Outcome::say("已开始记录，加密保存在本机，不会上传。密码管理器标记为敏感的内容会跳过，但并非所有应用都会标记"))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn searching_gif_finds_a_way_to_make_one() {
        let dir = tempfile::tempdir().unwrap();
        let items = super::list(&crate::store::Store::load(dir.path().into()));
        for word in ["gif", "动图"] {
            let hits = launcher_core::search::query(&items, &Default::default(), word, 9);
            assert!(super::on_home("gif"));
            assert_eq!(hits.first().map(|h| h.id.as_str()), Some("gif"), "{word}");
        }
    }
}
