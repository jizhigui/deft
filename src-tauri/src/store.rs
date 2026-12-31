//! 面板的数据：应用、剪贴板历史、设置。
use crate::actions::Action;
use launcher_core::files::{File, FileKind, Index};
use launcher_core::history::{ClipKind, Entry, History, Keep};
use launcher_core::search::{contains_all, query, Item, Kind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

pub type Shared = Mutex<Store>;

#[derive(Clone, Serialize, Deserialize)]
pub struct Excluded { pub id: String, pub name: String }

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub clip_enabled: bool,
    pub clip_paused: bool,
    pub excluded: Vec<Excluded>,
    /// 用户改过的热键；没改过的不出现
    pub hotkeys: HashMap<String, String>,
    /// 应用与命令的使用次数，用于排序；不含剪贴板
    pub usage: HashMap<String, u32>,
    /// 历史保留天数（0 为不限）与条数
    pub keep_days: u32,
    pub keep_count: u32,
    /// auto | light | dark
    pub theme: String,
    /// 没有结果时用哪个网站搜索，见 web.rs
    pub engine: String,
    /// 文件搜索的范围；没启用时为空
    pub file_dirs: Option<Vec<String>>,
    /// 录屏：开始前倒数、录下鼠标、每秒帧数、按屏幕原始像素录
    pub rec_countdown: bool,
    pub rec_cursor: bool,
    pub rec_fps: u32,
    pub rec_sharp: bool,
    /// 截图和录屏存在哪里；为空时是“图片/Deft”
    pub capture_dir: Option<String>,
    /// 看过或跳过了新手指引。旧版本升上来的也会看到一次
    pub guide_seen: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            clip_enabled: false, clip_paused: false, excluded: Vec::new(), hotkeys: HashMap::new(), usage: HashMap::new(),
            keep_days: 30, keep_count: 1000, theme: "auto".into(), engine: "bing".into(), file_dirs: None,
            rec_countdown: true, rec_cursor: true, rec_fps: 30, rec_sharp: true, capture_dir: None, guide_seen: false,
        }
    }
}
impl Settings {
    pub fn keep(&self) -> Keep { Keep { days: self.keep_days.into(), count: self.keep_count.into() } }
}

/// 用户保存的常用文字。单独存一个文件，不加密。
#[derive(Clone, Serialize, Deserialize)]
pub struct Snippet { pub id: u64, pub keyword: String, pub title: String, pub body: String }

pub struct Clip { pub entry: Entry, title: String, lower: String }

impl Clip {
    pub fn new(entry: Entry) -> Self {
        let title = match entry.kind {
            ClipKind::Image => format!("图片 {}", entry.head),
            ClipKind::File => {
                let names: Vec<_> = entry.head.lines().map(file_name).collect();
                match names.as_slice() {
                    [first, _, ..] => format!("{first} 等 {} 个文件", names.len()),
                    _ => names.concat(),
                }
            }
            ClipKind::Text => entry.head.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect(),
        };
        let lower = format!("{title}\n{}", entry.head).to_lowercase();
        Self { entry, title, lower }
    }

    /// 找到的词不在标题开头时，标题改从它附近开始，否则看不出为什么匹配。
    fn title_for(&self, needle: &str) -> String {
        let Some(word) = needle.split_whitespace().next().filter(|_| self.entry.kind == ClipKind::Text) else { return self.title.clone() };
        let lower: String = self.entry.head.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let Some(at) = lower.find(word).map(|i| lower[..i].chars().count()).filter(|n| *n > 24) else { return self.title.clone() };
        let text = self.entry.head.split_whitespace().collect::<Vec<_>>().join(" ");
        format!("…{}", text.chars().skip(at - 10).take(200).collect::<String>())
    }

    pub fn is_link(&self) -> bool { self.entry.kind == ClipKind::Text && crate::web::is_link(self.entry.head.trim()) }
}

pub fn file_name(path: &str) -> &str { path.rsplit(['/', '\\']).next().unwrap_or(path) }

/// 来源应用在库里存成“标识\t名称”。
pub fn split_source(source: &str) -> (&str, &str) { source.split_once('\t').unwrap_or((source, source)) }

#[derive(Default)]
pub struct Store {
    pub dir: PathBuf,
    pub settings: Settings,
    pub apps: Vec<Item>,
    pub clips: Vec<Clip>,
    pub history: Option<History>,
    /// 历史打不开的原因
    pub history_error: Option<String>,
    pub files: Index,
    pub snippets: Vec<Snippet>,
    snippet_items: Vec<Item>,
    /// 正在运行的应用，每次唤起时更新
    pub running: HashSet<String>,
    /// 还没有设置文件，说明是第一次使用
    pub first_run: bool,
    added: u32,
    /// 刚删掉的一条，可以撤销。只在内存里，面板收起、删下一条、清空或退出后就没有了
    pub deleted: Option<(Entry, Vec<u8>)>,
}

#[derive(Serialize)]
pub struct Row {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub hint: String,
    pub source: String,
    pub at: i64,
    pub pinned: bool,
    /// 用于取图标
    pub path: String,
    pub actions: &'static [Action],
    /// 第二行小字：文件所在的文件夹
    pub sub: String,
    pub running: bool,
}

/// 把用户目录写成 ~，路径更短。
pub fn short_path(path: &str) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\'])) => format!("~{rest}"),
        _ => path.into(),
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    let parsed = serde_json::from_slice(&bytes);
    // 读不懂时留一份原文件，否则下次保存就被覆盖了
    if parsed.is_err() { let _ = std::fs::rename(path, path.with_extension("json.bad")); }
    parsed.ok()
}

/// 先写临时文件再改名，避免写到一半断电留下坏文件。
fn write_json(path: &std::path::Path, value: &impl Serialize) -> std::io::Result<()> {
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(tmp, path)
}

pub fn now() -> i64 { chrono::Utc::now().timestamp_millis() }

impl Store {
    pub fn load(dir: PathBuf) -> Self {
        let first_run = !dir.join("settings.json").exists();
        let settings = read_json(&dir.join("settings.json")).unwrap_or_default();
        let mut store = Self { settings, first_run, ..Default::default() };
        store.set_snippets(read_json(&dir.join("snippets.json")).unwrap_or_default());
        store.dir = dir;
        store
    }

    pub fn save(&self) -> Result<(), String> {
        write_json(&self.dir.join("settings.json"), &self.settings).map_err(|e| format!("设置未保存：{e}"))
    }

    fn set_snippets(&mut self, list: Vec<Snippet>) {
        self.snippet_items = list.iter()
            .map(|s| Item::new(format!("snip:{}", s.id), Kind::Snippet, s.title.clone(), s.keyword.clone(), Some(s.keyword.as_str()).filter(|k| !k.is_empty())))
            .collect();
        self.snippets = list;
    }

    /// 写盘成功后才更新内存。
    pub fn save_snippets(&mut self, list: Vec<Snippet>) -> Result<(), String> {
        write_json(&self.dir.join("snippets.json"), &list).map_err(|e| format!("短语未保存：{e}"))?;
        self.set_snippets(list);
        Ok(())
    }

    pub fn use_item(&mut self, id: &str) {
        *self.settings.usage.entry(id.into()).or_default() += 1;
        let _ = self.save(); // 只影响排序，失败可忽略
    }

    pub fn reload_clips(&mut self) -> Result<(), String> {
        if let Some(h) = &self.history {
            h.prune(now(), self.settings.keep()).map_err(|e| e.to_string())?;
            self.clips = h.list().map_err(|e| e.to_string())?.into_iter().map(Clip::new).collect();
        }
        Ok(())
    }

    /// 放回刚删掉的那条，时间和置顶都和原来一样。
    pub fn undelete(&mut self) -> Result<(), String> {
        let (Some((e, body)), Some(h)) = (&self.deleted, &self.history) else { return Err("没有可以撤销的删除".into()) };
        let label = (e.kind == ClipKind::Image).then_some(e.head.as_str());
        let id = h.add(e.kind, body, label, e.source.as_deref(), e.used_at).map_err(|e| e.to_string())?;
        if e.pinned { h.set_pinned(id, true).map_err(|e| e.to_string())?; }
        self.deleted = None; // 写成功了才丢掉，失败时还能再试
        self.reload_clips()
    }

    pub fn add_clip(&mut self, kind: ClipKind, body: &[u8], label: Option<&str>, source: Option<&str>) -> Result<(), String> {
        let Some(h) = &self.history else { return Ok(()) };
        let at = now();
        let id = h.add(kind, body, label, source, at).map_err(|e| e.to_string())?;
        self.added += 1;
        if self.added % 50 == 0 { return self.reload_clips(); } // 顺便清理过期和超量的
        let clip = match self.clips.iter().position(|c| c.entry.id == id) {
            Some(i) => { let mut c = self.clips.remove(i); c.entry.used_at = at; c }
            None => {
                let head = match label {
                    Some(label) => label.to_string(),
                    None => String::from_utf8_lossy(&body[..body.len().min(10 * 1024)]).into_owned(),
                };
                Clip::new(Entry { id, kind, head, size: body.len() as i64, source: source.map(Into::into), pinned: false, used_at: at })
            }
        };
        let at = if clip.entry.pinned { 0 } else { self.clips.iter().take_while(|c| c.entry.pinned).count() };
        self.clips.insert(at, clip);
        Ok(())
    }

    /// 主列表。各类结果的先后固定：计算、应用与工具、短语、文件、剪贴板、网页搜索。
    pub fn search_all(&self, text: &str, limit: usize) -> Vec<Row> {
        let commands = crate::commands::list(self);
        let usage = &self.settings.usage;
        if text.trim().is_empty() {
            // 先列常用应用，再列主要命令，最后是其余应用；次要命令要搜才出现
            let count = |i: &Item| usage.get(&i.id).copied().unwrap_or(0);
            let mut top: Vec<&Item> = self.apps.iter().filter(|i| count(i) > 0).collect();
            top.sort_by_key(|i| std::cmp::Reverse(count(i)));
            top.truncate(if cfg!(target_os = "macos") { 3 } else { 4 }); // 和“工具”加起来正好一屏
            let rest = self.apps.iter().filter(|i| !top.iter().any(|t| t.id == i.id));
            let home = commands.iter().filter(|c| crate::commands::on_home(&c.id));
            return top.iter().copied().chain(home).chain(rest).take(limit).map(|i| self.item_row(i)).collect();
        }
        let mut rows = Vec::new();
        if let Some(a) = launcher_core::calc::answer(text) {
            rows.push(Row { sub: format!("{} =", a.formula), ..row(format!("calc:{text}"), "calc", a.display, crate::actions::CALC) });
        }
        let link = crate::web::as_url(text);
        if link.is_some() { rows.push(row(format!("web:{text}"), "web", format!("打开 {}", text.trim()), crate::actions::WEB)); }
        // 短码完全对上，就是要用它
        let word = text.trim().to_lowercase();
        let (exact, others): (Vec<&Item>, Vec<&Item>) = self.snippet_items.iter().partition(|i| i.target.to_lowercase() == word);
        rows.extend(exact.into_iter().map(|i| self.item_row(i)));
        rows.extend(query(commands.iter().chain(&self.apps), usage, text, 20).into_iter().map(|i| self.item_row(i)));
        rows.extend(query(others, usage, text, 5).into_iter().map(|i| self.item_row(i)));
        // 只输入一个字母时，匹配的文件太多，没有意义
        if word.chars().count() > 1 { rows.extend(self.file_rows(text, None, 8)); }
        rows.extend(self.clip_rows(text, None, 12));
        if link.is_none() { rows.push(row(format!("web:{text}"), "web", format!("用{}搜索“{}”", crate::web::name(&self.settings.engine), text.trim()), crate::actions::WEB)); }
        rows
    }

    pub fn search_files(&self, text: &str, kind: Option<FileKind>, limit: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        if self.settings.file_dirs.is_none() {
            rows.extend(crate::commands::list(self).iter().filter(|c| c.id == "files_on").map(|i| self.item_row(i)));
        }
        rows.extend(self.file_rows(text, kind, limit));
        rows
    }

    fn file_rows(&self, text: &str, kind: Option<FileKind>, limit: usize) -> Vec<Row> {
        self.files.query(text, kind, &self.settings.usage, now(), limit).into_iter().map(|f: &File| Row {
            sub: std::path::Path::new(&f.path).parent().map(|p| short_path(&p.to_string_lossy())).unwrap_or_default(),
            path: f.path.clone(),
            ..row(format!("file:{}", f.path), "doc", f.name.clone(), crate::actions::FILE)
        }).collect()
    }

    pub fn search_snippets(&self, text: &str) -> Vec<Row> {
        let mut rows: Vec<Row> = query(&self.snippet_items, &self.settings.usage, text, 200).into_iter().map(|i| self.item_row(i)).collect();
        if text.trim().is_empty() || rows.is_empty() {
            rows.extend(crate::commands::list(self).iter().filter(|c| c.id == "snippet_new").map(|i| self.item_row(i)));
        }
        rows
    }

    pub fn search_clips(&self, text: &str, kind: Option<ClipKind>, limit: usize) -> Vec<Row> {
        let mut rows = self.clip_rows(text, kind, limit);
        if self.history.is_none() || self.settings.clip_paused {
            // 没在记录时把开关放在最前面，否则用户不知道为什么没有内容
            let commands = crate::commands::list(self);
            let ids = ["clip_on", "clip_resume", "clip_unlock", "clip_reset"];
            let on: Vec<Row> = commands.iter().filter(|c| ids.contains(&c.id.as_str())).map(|i| self.item_row(i)).collect();
            rows.splice(0..0, on);
        }
        rows
    }

    fn clip_rows(&self, text: &str, kind: Option<ClipKind>, limit: usize) -> Vec<Row> {
        let needle = text.to_lowercase();
        self.clips.iter()
            .filter(|c| kind.is_none_or(|k| c.entry.kind == k) && contains_all(&c.lower, &needle))
            .take(limit)
            .map(|c| Row {
                source: c.entry.source.as_deref().map(|s| split_source(s).1.to_string()).unwrap_or_default(),
                at: c.entry.used_at,
                pinned: c.entry.pinned,
                ..row(format!("clip:{}", c.entry.id), c.entry.kind.as_str(), c.title_for(&needle), crate::actions::for_clip(c.entry.kind, c.is_link()))
            })
            .collect()
    }

    fn item_row(&self, item: &Item) -> Row {
        use crate::actions::{APP, COMMAND, RUNNING_APP, SNIPPET};
        match item.kind {
            Kind::App => {
                let running = self.running.contains(&item.target);
                Row { path: item.target.clone(), running, ..row(item.id.clone(), "app", item.title.clone(), if running { RUNNING_APP } else { APP }) }
            }
            Kind::Command => Row { hint: item.target.clone(), ..row(item.id.clone(), "command", item.title.clone(), COMMAND) },
            Kind::Snippet => Row { hint: item.target.clone(), ..row(item.id.clone(), "snippet", item.title.clone(), SNIPPET) },
        }
    }
}

/// 截图文件夹里最近的图片和录像。kind：image 只看截图，video 只看录屏
pub fn shot_rows(dir: &str, text: &str, kind: &str) -> Vec<Row> {
    crate::capture::recent(dir, text, 200).into_iter().filter(|(p, _)| kind.is_empty() || p.to_lowercase().ends_with(".png") == (kind == "image")).map(|(path, at)| {
        let picture = path.to_lowercase().ends_with(".png");
        let name = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Row { at, path: path.clone(), ..row(format!("shot:{path}"), if picture { "shot" } else { "movie" }, name, crate::actions::for_shot(&path)) }
    }).collect()
}

fn row(id: String, kind: &'static str, title: String, actions: &'static [Action]) -> Row {
    Row { id, kind, title, actions, hint: String::new(), source: String::new(), at: 0, pinned: false, path: String::new(), sub: String::new(), running: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(dir: &std::path::Path) -> Store {
        Store {
            history: Some(History::open(dir, [1; 32]).unwrap()),
            apps: vec![Item::new("/A/Safari.app".into(), Kind::App, "Safari".into(), "/A/Safari.app".into(), None)],
            ..Store::load(dir.into())
        }
    }
    fn titles(rows: &[Row]) -> Vec<&str> { rows.iter().map(|r| r.title.as_str()).collect() }

    #[test]
    fn recopied_text_moves_up_but_stays_below_pinned() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        for t in ["p", "a", "b"] { s.add_clip(ClipKind::Text, t.as_bytes(), None, None).unwrap(); }
        let id = s.clips.iter().find(|c| c.title == "p").unwrap().entry.id;
        s.history.as_ref().unwrap().set_pinned(id, true).unwrap();
        s.reload_clips().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2)); // 时间精确到毫秒，同一毫秒内分不出先后
        s.add_clip(ClipKind::Text, b"a", None, None).unwrap();
        assert_eq!(titles(&s.search_clips("", None, 9)), ["p", "a", "b"]);
        let memory: Vec<i64> = s.clips.iter().map(|c| c.entry.id).collect();
        s.reload_clips().unwrap();
        assert_eq!(memory, s.clips.iter().map(|c| c.entry.id).collect::<Vec<_>>()); // 内存与库一致
    }

    #[test]
    fn a_deleted_clip_comes_back_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        s.add_clip(ClipKind::Text, b"old", None, Some("com.a\tA")).unwrap();
        s.add_clip(ClipKind::Image, b"png", Some("2×2"), None).unwrap();
        for c in &s.clips { s.history.as_ref().unwrap().set_pinned(c.entry.id, c.entry.kind == ClipKind::Image).unwrap(); }
        s.reload_clips().unwrap();
        let shape = |s: &Store| s.clips.iter().map(|c| (c.entry.head.clone(), c.entry.pinned, c.entry.used_at, c.entry.source.clone())).collect::<Vec<_>>();
        let before = shape(&s);
        for i in 0..2 {
            let e = s.clips[i].entry.clone();
            s.deleted = Some((e.clone(), s.history.as_ref().unwrap().body(e.id).unwrap()));
            s.history.as_ref().unwrap().delete(e.id).unwrap();
            s.reload_clips().unwrap();
            assert_eq!(s.clips.len(), 1);
            s.undelete().unwrap();
            assert_eq!(shape(&s), before);
            assert!(s.history.as_ref().unwrap().body(s.clips[0].entry.id).is_ok()); // 图片文件也回来了
        }
        assert!(s.undelete().is_err()); // 只能撤销一次
    }

    #[test]
    fn filters_and_searches_full_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        let long = format!("{} 结尾关键词", "x ".repeat(300));
        s.add_clip(ClipKind::Text, long.as_bytes(), None, Some("com.a\t备忘录")).unwrap();
        s.add_clip(ClipKind::File, b"/tmp/a.pdf\n/tmp/b.pdf", None, None).unwrap();
        assert_eq!(s.search_clips("关键词", None, 9).len(), 1);
        assert_eq!(s.search_clips("关键词", None, 9)[0].source, "备忘录");
        assert_eq!(titles(&s.search_clips("", Some(ClipKind::File), 9)), ["a.pdf 等 2 个文件"]);
        assert!(s.search_clips("", Some(ClipKind::Image), 9).is_empty());
    }

    #[test]
    fn clips_are_not_mixed_into_empty_main_list() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        s.add_clip(ClipKind::Text, b"saf note", None, None).unwrap();
        assert!(s.search_all("", 50).iter().all(|r| r.kind != "text"));
        assert_eq!(titles(&s.search_all("saf", 50)), ["Safari", "saf note", "用必应搜索“saf”"]);
    }

    #[test]
    fn order_of_mixed_results_is_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        s.save_snippets(vec![
            Snippet { id: 1, keyword: "safe".into(), title: "安全提示".into(), body: "x".into() },
            Snippet { id: 2, keyword: "z".into(), title: "Safari 帮手".into(), body: "y".into() },
        ]).unwrap();
        s.files.files.push(File::new("/d/safe.pdf".into(), "safe.pdf".into(), false, 0));
        s.add_clip(ClipKind::Text, b"safe word", None, None).unwrap();
        let kinds = |rows: &[Row]| rows.iter().map(|r| r.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&s.search_all("safe", 50)), ["snippet", "doc", "text", "web"]);
        assert_eq!(kinds(&s.search_all("saf", 50)), ["app", "snippet", "snippet", "doc", "text", "web"]);
        assert_eq!(kinds(&s.search_all("1+1", 50)), ["calc", "web"]);
        assert_eq!(titles(&s.search_all("https://a.com/b", 50))[0], "打开 https://a.com/b");
        assert_eq!(Store::load(dir.path().into()).search_snippets("").len(), 3); // 两条短语加“新建”
    }

    #[test]
    fn title_moves_to_the_match() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        s.add_clip(ClipKind::Text, format!("{}\n结尾 KeyWord 在这里", "甲乙丙丁 ".repeat(30)).as_bytes(), None, None).unwrap();
        assert!(s.search_clips("keyword", None, 9)[0].title.starts_with("…") && s.search_clips("keyword", None, 9)[0].title.contains("KeyWord 在这里"));
        assert!(s.search_clips("甲乙", None, 9)[0].title.starts_with("甲乙"));
    }

    #[test]
    fn broken_settings_are_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{oops").unwrap();
        let s = Store::load(dir.path().into());
        s.save().unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), "{oops");
    }

    #[test]
    fn old_settings_get_new_defaults() {
        let s: Settings = serde_json::from_str(r#"{"clip_enabled":true}"#).unwrap();
        assert!(s.clip_enabled && s.keep_days == 30 && s.keep_count == 1000 && s.file_dirs.is_none());
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path());
        s.settings.clip_enabled = true;
        s.settings.excluded.push(Excluded { id: "com.x".into(), name: "X".into() });
        s.save().unwrap();
        let again = Store::load(dir.path().into());
        assert!(again.settings.clip_enabled && again.settings.excluded[0].id == "com.x");
    }
}
