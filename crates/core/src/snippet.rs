//! 短语模板。占位符只替换一遍，填进去的内容里就算有花括号也不会再展开。

/// 占位符：{date} {date:yyyy-MM-dd} {time} {clipboard} {input:姓名}；不认识的原样保留。
fn parts(template: &str) -> Vec<(&str, Option<(&str, &str)>)> {
    let (mut out, mut rest) = (Vec::new(), template);
    while let Some(start) = rest.find('{') {
        let found = rest[start..].find('}').map(|len| &rest[start..start + len + 1]);
        let Some(raw) = found else { break };
        let inner = &raw[1..raw.len() - 1];
        let (name, arg) = inner.split_once(':').unwrap_or((inner, ""));
        let (name, arg) = (name.trim(), arg.trim());
        let known = matches!(name, "date" | "time" | "clipboard") || (name == "input" && !arg.is_empty());
        if known {
            out.push((&rest[..start], None));
            out.push((raw, Some((name, arg))));
            rest = &rest[start + raw.len()..];
        } else {
            out.push((&rest[..start + 1], None)); // 只跳过这个花括号，后面可能还有
            rest = &rest[start + 1..];
        }
    }
    out.push((rest, None));
    out
}

/// 需要用户填写的项，按出现顺序，重名的只问一次。
pub fn fields(template: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, p) in parts(template) {
        if let Some(("input", name)) = p { if !out.iter().any(|n| n == name) { out.push(name.into()); } }
    }
    out
}

pub fn uses_clipboard(template: &str) -> bool { parts(template).iter().any(|(_, p)| matches!(p, Some(("clipboard", _)))) }

/// date 收到的是 strftime 格式。没填的输入项显示成 “〔姓名〕”。
pub fn expand(template: &str, date: impl Fn(&str) -> String, clipboard: &str, values: &[(String, String)]) -> String {
    parts(template).into_iter().map(|(raw, p)| match p {
        None => raw.to_string(),
        Some(("clipboard", _)) => clipboard.to_string(),
        Some(("input", name)) => values.iter().find(|(n, _)| n == name).map_or_else(|| format!("〔{name}〕"), |(_, v)| v.clone()),
        Some(("time", "")) => date("%H:%M"),
        Some((_, "")) => date("%Y-%m-%d"),
        Some((_, format)) => date(&strftime(format)),
    }).collect()
}

fn strftime(format: &str) -> String {
    let mut out = format.replace('%', "%%");
    for (from, to) in [("yyyy", "%Y"), ("yy", "%y"), ("MM", "%m"), ("dd", "%d"), ("HH", "%H"), ("mm", "%M"), ("ss", "%S")] { out = out.replace(from, to); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn show(t: &str, values: &[(&str, &str)]) -> String {
        let values: Vec<_> = values.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        expand(t, |f| format!("<{f}>"), "剪贴板{date}", &values)
    }

    #[test]
    fn expands_once() {
        assert_eq!(show("{input:姓名} 您好，今天 {date}，{clipboard}", &[("姓名", "{time}")]), "{time} 您好，今天 <%Y-%m-%d>，剪贴板{date}");
        assert_eq!(show("{date:yyyy年MM月dd日} {time}", &[]), "<%Y年%m月%d日> <%H:%M>");
    }

    #[test]
    fn keeps_unknown_braces() {
        for t in ["fn main() { let a = {}; }", "{", "}{", "{unknown}", "{input:}", ""] { assert_eq!(show(t, &[]), t); }
        assert_eq!(show("{ {time}", &[]), "{ <%H:%M>");
    }

    #[test]
    fn lists_fields_once_in_order() {
        assert_eq!(fields("{input:姓名} {input:日期} {input: 姓名}"), ["姓名", "日期"]);
        assert_eq!(show("{input:姓名}", &[]), "〔姓名〕");
        assert!(uses_clipboard("a{clipboard}") && !uses_clipboard("clipboard"));
    }
}
