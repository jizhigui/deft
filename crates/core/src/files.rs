//! 文件名索引。只放内存，不写磁盘；只看文件名，不读内容。
use crate::search::pinyin_of;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const DAY_MS: i64 = 24 * 3600 * 1000;
/// 这些文件夹里几乎都是程序生成的文件
const SKIP: [&str; 6] = ["node_modules", "target", "__pycache__", "venv", "Pods", "DerivedData"];
/// 看起来是文件夹，对用户来说是一个文件
const PACKAGES: [&str; 12] = ["app", "bundle", "framework", "photoslibrary", "xcodeproj", "xcworkspace", "pages", "numbers", "key", "rtfd", "pkg", "plugin"];

#[derive(Clone, Copy, PartialEq)]
pub enum FileKind { Folder, Image, Document, Other }

pub struct File {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    pub modified: i64,
    lower: String,
    /// 含汉字时为“全拼\n首字母”
    pinyin: Option<String>,
}

#[derive(Default)]
pub struct Index {
    pub files: Vec<File>,
    /// 读不了的目录，多半是没有授权
    pub denied: Vec<String>,
    /// 达到上限，没有全部收录
    pub full: bool,
}

fn kind_of(name: &str, folder: bool) -> FileKind {
    if folder { return FileKind::Folder; }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "svg" | "tiff" | "bmp" | "psd" | "ico" => FileKind::Image,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "csv" | "rtf" | "rtfd" | "pages" | "numbers" | "key" | "html" | "epub" => FileKind::Document,
        _ => FileKind::Other,
    }
}

impl File {
    pub fn new(path: String, name: String, folder: bool, modified: i64) -> Self {
        let pinyin = pinyin_of(&name).map(|(full, initials)| format!("{full}\n{initials}").to_lowercase());
        Self { lower: name.to_lowercase(), kind: kind_of(&name, folder), path, name, modified, pinyin }
    }
}

/// 一层一层往下找：达到上限时，留下的是离根目录近的，而不是某个深层目录里的一堆。
pub fn scan(roots: &[PathBuf], limit: usize) -> Index {
    let mut out = Index::default();
    let mut queue: VecDeque<PathBuf> = roots.iter().cloned().collect();
    while let Some(dir) = queue.pop_front() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => { if roots.contains(&dir) { out.denied.push(dir.to_string_lossy().into_owned()); } continue; }
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            // file_type 不跟随符号链接，不会绕圈
            let Ok(kind) = entry.file_type() else { continue };
            if name.starts_with(['.', '~']) || name == "desktop.ini" || kind.is_symlink() { continue; }
            if out.files.len() >= limit { out.full = true; return out; }
            let path = entry.path();
            // 根目录可能互相包含，已经单独列出的不再重复进入
            let package = path.extension().and_then(|e| e.to_str()).is_some_and(|e| PACKAGES.contains(&e.to_lowercase().as_str()));
            let folder = kind.is_dir() && !package;
            if folder && !SKIP.contains(&name.as_str()) && !roots.contains(&path) { queue.push_back(path.clone()); }
            let modified = entry.metadata().and_then(|m| m.modified()).ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
            out.files.push(File::new(path.to_string_lossy().into_owned(), name, folder, modified));
        }
    }
    out
}

impl Index {
    pub fn find(&self, path: &str) -> Option<&File> { self.files.iter().find(|f| f.path == path) }

    /// 每个词都要出现；至少一个在文件名里，其余可以是上级文件夹的名字。没有输入时按修改时间列出最近的文件。
    pub fn query(&self, text: &str, kind: Option<FileKind>, usage: &HashMap<String, u32>, now: i64, limit: usize) -> Vec<&File> {
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut hits: Vec<(i32, &File)> = self.files.iter()
            .filter(|f| match kind { Some(k) => f.kind == k, None => !words.is_empty() || f.kind != FileKind::Folder })
            .filter_map(|f| Some((score(f, &words, usage, now)?, f)))
            .collect();
        let order = |a: &(i32, &File), b: &(i32, &File)| b.0.cmp(&a.0).then(b.1.modified.cmp(&a.1.modified)).then(a.1.path.cmp(&b.1.path));
        // 命中可能有几万条，只排前面的
        if hits.len() > limit && limit > 0 { hits.select_nth_unstable_by(limit - 1, order); hits.truncate(limit); }
        hits.sort_unstable_by(order);
        hits.into_iter().take(limit).map(|(_, f)| f).collect()
    }
}

fn score(f: &File, words: &[&str], usage: &HashMap<String, u32>, now: i64) -> Option<i32> {
    if words.is_empty() { return Some(0); }
    let in_name = |word: &str| Some(match f.lower.find(word) {
        Some(0) if f.lower.len() == word.len() || f.lower[word.len()..].starts_with('.') => 100,
        Some(0) => 60,
        Some(i) if !f.lower[..i].ends_with(char::is_alphanumeric) => 40,
        Some(_) => 20,
        None => {
            let p = f.pinyin.as_ref()?;
            let at = p.find(word)?;
            if at == 0 || p[..at].ends_with('\n') { 50 } else { 20 }
        }
    });
    let found: Vec<Option<i32>> = if let [one] = words { vec![Some(in_name(one)?)] } else { words.iter().map(|w| in_name(w)).collect() };
    if found.iter().all(Option::is_none) { return None; } // 先看文件名，绝大多数在这里就排除了
    let mut total: i32 = found.iter().flatten().sum();
    if found.contains(&None) {
        let parent = Path::new(&f.path).parent()?.to_string_lossy().to_lowercase();
        if !words.iter().zip(&found).all(|(w, p)| p.is_some() || parent.contains(w)) { return None; }
        total += 5;
    }
    let age = now - f.modified;
    total += if age < DAY_MS { 15 } else if age < 7 * DAY_MS { 10 } else if age < 30 * DAY_MS { 5 } else { 0 };
    if !usage.is_empty() { total += usage.get(&f.path).copied().unwrap_or(0).min(10) as i32 * 5; }
    Some(total - (f.lower.chars().count() / 4).min(12) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000_000;
    fn index(names: &[&str]) -> Index {
        Index { files: names.iter().map(|p| File::new(p.to_string(), p.rsplit('/').next().unwrap().into(), !p.contains('.'), 0)).collect(), ..Default::default() }
    }
    fn names(i: &Index, q: &str) -> Vec<String> { i.query(q, None, &HashMap::new(), NOW, 9).iter().map(|f| f.name.clone()).collect() }

    #[test]
    fn ranks_exact_then_prefix_then_inside() {
        let i = index(&["/a/my-report.pdf", "/a/preport.txt", "/a/reports.txt", "/a/report.pdf", "/a/other.pdf"]);
        assert_eq!(names(&i, "report"), ["report.pdf", "reports.txt", "my-report.pdf", "preport.txt"]);
    }

    #[test]
    fn every_word_must_match_and_folders_count() {
        let i = index(&["/工作/季度报告.pdf", "/工作/季度报告.docx", "/家/报告.pdf"]);
        assert_eq!(names(&i, "pdf 季度"), ["季度报告.pdf"]);
        assert_eq!(names(&i, "工作 pdf"), ["季度报告.pdf"]);
        assert!(names(&i, "工作").is_empty()); // 只有文件夹名对上，不列出里面的全部文件
        assert_eq!(names(&i, "pdf jidu"), ["季度报告.pdf"]);
        assert_eq!(names(&i, "jdbg").len(), 2);
    }

    #[test]
    fn empty_query_lists_recent_files_only() {
        let mut i = index(&["/a/old.txt", "/a/new.txt", "/a/folder"]);
        i.files[1].modified = 5;
        i.files[2].modified = 9;
        assert_eq!(names(&i, ""), ["new.txt", "old.txt"]);
        assert_eq!(i.query("", Some(FileKind::Folder), &HashMap::new(), NOW, 9)[0].name, "folder");
    }

    #[test]
    fn scan_skips_noise_and_stops_at_limit() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        for d in ["a/b", "node_modules/x", ".git", "Demo.app/Contents"] { std::fs::create_dir_all(at(d)).unwrap(); }
        for f in ["a/b/deep.txt", "top.txt", ".hidden", "node_modules/x/index.js", "Demo.app/Contents/Info.plist"] { std::fs::write(at(f), "").unwrap(); }
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path(), at("loop")).unwrap();
        let all = scan(&[dir.path().into(), at("missing")], 100);
        let mut found: Vec<&str> = all.files.iter().map(|f| f.name.as_str()).collect();
        found.sort();
        assert_eq!(found, ["Demo.app", "a", "b", "deep.txt", "node_modules", "top.txt"]);
        assert_eq!(all.denied.len(), 1);
        assert!(!all.full && scan(&[dir.path().into()], 2).full);
        // 根目录互相包含时不重复
        assert_eq!(scan(&[dir.path().into(), at("a")], 100).files.iter().filter(|f| f.name == "deep.txt").count(), 1);
    }

    /// cargo test --release -- --ignored --nocapture
    #[test]
    #[ignore]
    fn perf_50k_files() {
        let words = ["report", "设计稿", "budget", "index", "Main", "controller", "发票", "photo"];
        let i = Index { files: (0..50_000).map(|i| { let n = format!("{}-{}_{i}.txt", words[i % 8], words[i / 8 % 8]); File::new(format!("/tmp/{n}"), n, false, i as i64) }).collect(), ..Default::default() };
        for q in ["re", "report", "fapiao", "main budget", "zzz", ""] {
            let mut ms = Vec::new();
            for _ in 0..40 { let t = std::time::Instant::now(); std::hint::black_box(i.query(q, None, &HashMap::new(), NOW, 50)); ms.push(t.elapsed().as_secs_f64() * 1e3); }
            ms.sort_by(f64::total_cmp);
            println!("5 万个文件 {q:12} 最快 {:.2} P50={:.2}ms P95={:.2}ms", ms[0], ms[20], ms[38]);
        }
    }
}
