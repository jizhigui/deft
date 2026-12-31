//! 模糊匹配。匹配键在入库时算好，查询时只做比较。
use pinyin::ToPinyin;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    App,
    /// 面板自带的操作，如“截图”
    Command,
    /// 用户保存的常用文字
    Snippet,
}

pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    /// 应用为路径；命令为快捷键提示
    pub target: String,
    keys: Vec<Key>,
}

impl Item {
    /// `alias` 是另一个也能搜到的名字，例如“微信”的文件名 WeChat。
    pub fn new(id: String, kind: Kind, title: String, target: String, alias: Option<&str>) -> Self {
        let mut keys = keys_for(&title);
        if let Some(alias) = alias.filter(|a| *a != title) {
            keys.extend(keys_for(alias));
        }
        Item { id, kind, title, target, keys }
    }
}

struct Key {
    chars: Vec<char>,
    /// 该位置是否是单词开头（空格、符号后，或驼峰）
    boundary: Vec<bool>,
}

impl Key {
    fn new(text: &str) -> Self {
        let (mut chars, mut boundary) = (Vec::new(), Vec::new());
        let mut prev = ' ';
        for c in text.chars() {
            let start = !prev.is_alphanumeric() || (c.is_uppercase() && prev.is_lowercase());
            for (i, lower) in c.to_lowercase().enumerate() {
                chars.push(lower);
                boundary.push(i == 0 && start);
            }
            prev = c;
        }
        Key { chars, boundary }
    }
}

/// 含汉字时返回（全拼，首字母）：“微信” → “WeiXin”、“wx”。
pub fn pinyin_of(text: &str) -> Option<(String, String)> {
    if text.is_ascii() { return None; }
    let (mut full, mut initials, mut has_han) = (String::new(), String::new(), false);
    for (c, py) in text.chars().zip(text.to_pinyin()) {
        match py {
            Some(py) => {
                has_han = true;
                let mut letters = py.plain().chars();
                if let Some(first) = letters.next() {
                    full.extend(first.to_uppercase());
                    full.extend(letters);
                    initials.push(first);
                }
            }
            None => {
                full.push(c);
                initials.push(c);
            }
        }
    }
    has_han.then_some((full, initials))
}

fn keys_for(text: &str) -> Vec<Key> {
    let mut keys = vec![Key::new(text)];
    if let Some((full, initials)) = pinyin_of(text) { keys.extend([Key::new(&full), Key::new(&initials)]); }
    keys
}

/// 剪贴板正文用包含匹配：长文本做子序列匹配几乎什么都能命中。
/// 空格分隔的词要全部出现；`needle` 须已转为小写。
pub fn contains_all(lower_text: &str, needle: &str) -> bool {
    needle.split_whitespace().all(|word| lower_text.contains(word))
}

pub fn query<'a>(
    items: impl IntoIterator<Item = &'a Item>,
    usage: &HashMap<String, u32>,
    raw: &str,
    limit: usize,
) -> Vec<&'a Item> {
    let q: Vec<char> = raw.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return items.into_iter().take(limit).collect();
    }
    let mut hits: Vec<(i32, usize, &Item)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let best = item.keys.iter().filter_map(|key| score(&q, key)).max()?;
            // 字母零散地碰巧出现在长名字里，不算找到，否则会把真正要找的文件挤下去
            if q.len() >= 3 && best < q.len() as i32 * 18 { return None; }
            let used = usage.get(&item.id).copied().unwrap_or(0).min(20) as i32;
            Some((best + used * 3, i, item))
        })
        .collect();
    hits.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.into_iter().take(limit).map(|(_, _, item)| item).collect()
}

/// 先试“单词开头优先”，走不通再退回普通贪心，避免漏匹配。
fn score(q: &[char], key: &Key) -> Option<i32> {
    walk(q, key, true).or_else(|| walk(q, key, false))
}

fn walk(q: &[char], key: &Key, prefer_boundary: bool) -> Option<i32> {
    let t = &key.chars;
    if q.len() > t.len() {
        return None;
    }
    let (mut pos, mut total) = (0usize, 0i32);
    for (n, &c) in q.iter().enumerate() {
        let first = (pos..t.len()).find(|&j| t[j] == c)?;
        let adjacent = n > 0 && first == pos; // 紧接上一个命中
        let found = if adjacent || !prefer_boundary {
            first
        } else {
            (first..t.len()).find(|&j| t[j] == c && key.boundary[j]).unwrap_or(first)
        };
        total += 10;
        if adjacent {
            total += 15;
        }
        if key.boundary[found] {
            total += 20;
        }
        if found == 0 {
            total += 15;
        }
        pos = found + 1;
    }
    Some(total - (t.len() - q.len()).min(30) as i32) // 惩罚过长的目标
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(titles: &[&str]) -> Vec<Item> {
        titles.iter().map(|t| Item::new(t.to_string(), Kind::App, t.to_string(), String::new(), None)).collect()
    }
    fn top(list: &[Item], q: &str) -> Option<String> {
        query(list, &HashMap::new(), q, 10).first().map(|i| i.title.clone())
    }

    #[test]
    fn finds_by_abbreviation_and_pinyin() {
        let list = items(&["Visual Studio Code", "Safari", "微信", "System Settings", "备忘录", "Slack"]);
        for (q, want) in [
            ("vsc", "Visual Studio Code"),
            ("wx", "微信"),
            ("weixin", "微信"),
            ("bwl", "备忘录"),
            ("sett", "System Settings"),
        ] {
            assert_eq!(top(&list, q).as_deref(), Some(want), "查询 {q}");
        }
        assert_eq!(top(&list, "zzz"), None);
    }

    #[test]
    fn boundary_preference_never_loses_a_match() {
        assert!(top(&items(&["ab ba"]), "abba").is_some());
        assert!(top(&items(&["xay a"]), "ay").is_some());
    }

    #[test]
    fn scattered_letters_do_not_count() {
        let list = items(&["Script Editor Reporter", "Screen Sharing", "Safari", "Google Chrome"]);
        assert_eq!(top(&list, "sfr").as_deref(), Some("Safari"));
        assert_eq!(top(&list, "chrm").as_deref(), Some("Google Chrome"));
        assert_eq!(top(&list, "report").as_deref(), Some("Script Editor Reporter"));
        assert_eq!(top(&list, "epsg"), None);
    }

    #[test]
    fn alias_is_searchable() {
        let list = [Item::new("1".into(), Kind::App, "微信".into(), String::new(), Some("WeChat"))];
        assert!(top(&list, "wechat").is_some());
    }

    #[test]
    fn frequent_items_rank_higher() {
        let list = items(&["Safari", "Safe"]);
        let usage = HashMap::from([("Safari".to_string(), 10)]);
        assert_eq!(query(&list, &usage, "saf", 10)[0].title, "Safari");
        assert_eq!(top(&list, "saf").as_deref(), Some("Safe"));
    }

    #[test]
    fn clip_text_needs_every_word() {
        assert!(contains_all("会议地址 上海 office", "上海 off"));
        assert!(!contains_all("会议地址 上海", "上海 北京"));
        assert!(contains_all("x", ""));
    }

    #[test]
    fn empty_query_and_limit() {
        let list = items(&["a", "b", "c"]);
        assert_eq!(query(&list, &HashMap::new(), "  ", 2).len(), 2);
        assert!(query(&items(&[""]), &HashMap::new(), "a", 2).is_empty());
    }

    /// 只在 release 下有意义：cargo test --release -- --ignored --nocapture
    #[test]
    #[ignore]
    fn perf_50k() {
        let words = ["report", "Design", "budget", "index", "Main", "controller", "invoice", "photo"];
        let list: Vec<Item> = (0..50_000usize)
            .map(|i| format!("{}-{}_{i}.txt", words[i % 8], words[i / 8 % 8]))
            .map(|t| Item::new(t.clone(), Kind::App, t, String::new(), None))
            .collect();
        let mut ms = Vec::new();
        for q in ["r", "re", "des", "dsgn", "invoice", "mainctrl", "bud12", "zzz"] {
            for _ in 0..20 {
                let t = std::time::Instant::now();
                std::hint::black_box(query(&list, &HashMap::new(), q, 50));
                ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
        }
        ms.sort_by(f64::total_cmp);
        println!("5 万条 P50={:.2}ms P95={:.2}ms", ms[ms.len() / 2], ms[ms.len() * 95 / 100]);
    }
}
