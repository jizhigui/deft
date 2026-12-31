//! 打开网址、用默认浏览器搜索。只在用户按回车后才打开浏览器，本应用自己不联网。
const ENGINES: [(&str, &str, &str); 3] = [
    ("bing", "必应", "https://www.bing.com/search?q="),
    ("baidu", "百度", "https://www.baidu.com/s?wd="),
    ("google", " Google ", "https://www.google.com/search?q="),
];

fn engine(id: &str) -> (&'static str, &'static str, &'static str) { ENGINES.into_iter().find(|e| e.0 == id).unwrap_or(ENGINES[0]) }
pub fn known(id: &str) -> bool { ENGINES.iter().any(|e| e.0 == id) }
pub fn name(id: &str) -> &'static str { engine(id).1 }

pub fn is_link(text: &str) -> bool {
    ["http://", "https://"].iter().any(|s| text.strip_prefix(s).is_some_and(|rest| !rest.is_empty()))
        && !text.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// 输入的就是网址时返回完整地址；只认常见后缀，避免把 notes.md 当成网站。
pub fn as_url(text: &str) -> Option<String> {
    let text = text.trim();
    if is_link(text) { return Some(text.into()); }
    let host = text.split(['/', '?', '#', ':']).next()?;
    let (name, suffix) = host.rsplit_once('.')?;
    let common = ["com", "cn", "net", "org", "io", "dev", "ai", "co", "jp", "app", "me", "gov", "edu"];
    let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && common.contains(&suffix.to_lowercase().as_str());
    (valid && !text.contains(char::is_whitespace)).then(|| format!("https://{text}"))
}

pub fn open(text: &str, engine_id: &str) -> Result<(), String> {
    let url = as_url(text).unwrap_or_else(|| engine(engine_id).2.to_string() + &encode(text.trim()));
    if crate::diag::selftest() { println!("  [打开网页] {url}"); return Ok(()); }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| format!("无法打开浏览器：{e}"))
}

fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_addresses() {
        assert_eq!(as_url("github.com/a?b=1").as_deref(), Some("https://github.com/a?b=1"));
        assert_eq!(as_url("http://localhost:3000").as_deref(), Some("http://localhost:3000"));
        for t in ["notes.md", "report.pdf", "1.5", "a.b", ".com", "github.com 登录", "javascript:alert(1)", "file:///etc/hosts", "https://"] { assert_eq!(as_url(t), None, "{t}"); }
    }
    #[test]
    fn encodes_query() { assert_eq!(encode("a b&中"), "a%20b%26%E4%B8%AD"); }
}
