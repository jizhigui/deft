//! 四则计算与单位换算。用十进制小数，所以 0.1+0.2 得 0.3。
use rust_decimal::prelude::*;

pub struct Answer {
    /// 整理过的算式，如 “1200 × 3”
    pub formula: String,
    /// 不带千分位，可直接粘贴
    pub result: String,
    /// 带千分位，用于显示
    pub display: String,
}

pub fn answer(text: &str) -> Option<Answer> {
    let text = normalize(text);
    convert(&text).or_else(|| calculate(&text))
}

/// 全角符号换成半角，去掉末尾等号。
fn normalize(text: &str) -> String {
    let text: String = text.chars().map(|c| match c {
        '×' | '＊' => '*', '÷' | '／' => '/', '＋' => '+', '－' | '−' => '-', '（' => '(', '）' => ')',
        '，' => ',', '．' => '.', '％' => '%', '＝' => '=', '\u{3000}' => ' ',
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
        _ => c,
    }).collect();
    text.trim().trim_end_matches(['=', ' ']).to_lowercase()
}

fn finish(formula: String, value: Decimal, unit: &str) -> Answer {
    // 除不尽时保留 10 位；很小的数改按有效数字，避免显示成 0
    let mut v = value.round_dp(10);
    if v.is_zero() && !value.is_zero() { v = value.round_sf(6).unwrap_or(value); }
    let result = v.normalize().to_string();
    let result = if result == "-0" { "0".into() } else { result };
    let (int, frac) = result.split_once('.').map_or((result.as_str(), None), |(a, b)| (a, Some(b)));
    let (sign, digits) = int.strip_prefix('-').map_or(("", int), |d| ("-", d));
    let mut display = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { display.push(','); }
        display.push(c);
    }
    if let Some(f) = frac { display.push('.'); display.push_str(f); }
    if !unit.is_empty() { display.push(' '); display.push_str(unit); }
    Answer { formula, result, display }
}

// ---- 算式 ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token { Num(Decimal), Op(char) }

fn tokens(text: &str) -> Option<Vec<Token>> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        match c[i] {
            ' ' => i += 1,
            '0'..='9' | '.' => {
                let mut n = String::new();
                // 逗号只当千分位：后面必须正好跟三位数字
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || (c[i] == ','
                    && c.get(i + 1..i + 4).is_some_and(|d| d.iter().all(char::is_ascii_digit))
                    && !c.get(i + 4).is_some_and(char::is_ascii_digit))) {
                    if c[i] != ',' { n.push(c[i]); }
                    i += 1;
                }
                out.push(Token::Num(Decimal::from_str(&n).ok()?));
            }
            '*' if c.get(i + 1) == Some(&'*') => { out.push(Token::Op('^')); i += 2; }
            'x' => { out.push(Token::Op('*')); i += 1; } // 3x4
            op @ ('+' | '-' | '*' | '/' | '^' | '%' | '(' | ')') => { out.push(Token::Op(op)); i += 1; }
            _ => return None,
        }
    }
    Some(out)
}

fn calculate(text: &str) -> Option<Answer> {
    let list = tokens(text)?;
    let ops: Vec<char> = list.iter().skip(1).filter_map(|t| if let Token::Op(c) = t { Some(*c) } else { None }).collect();
    if ops.iter().all(|c| "()".contains(*c)) { return None; } // 只有数字，不算算式
    // 2026-12-29、138-1234-5678 是日期和电话，不是减法
    if ops.len() > 1 && ops.iter().all(|c| *c == '-') && !text.contains(' ') { return None; }
    let mut p = Parser { list: &list, at: 0, depth: 0 };
    let value = p.sum()?;
    if p.at != list.len() { return None; }
    let mut formula = String::new();
    for (i, t) in list.iter().enumerate() {
        match t {
            Token::Num(n) => formula += &n.to_string(),
            Token::Op(c @ ('(' | ')' | '%' | '^')) => formula.push(*c),
            Token::Op('-') if i == 0 || matches!(list[i - 1], Token::Op(c) if c != ')' && c != '%') => formula.push('-'),
            Token::Op(c) => { formula.push(' '); formula.push(match c { '*' => '×', '/' => '÷', c => *c }); formula.push(' '); }
        }
    }
    Some(finish(formula, value, ""))
}

struct Parser<'a> { list: &'a [Token], at: usize, depth: u8 }

impl Parser<'_> {
    fn eat(&mut self, ops: &str) -> Option<char> {
        match self.list.get(self.at) {
            Some(Token::Op(c)) if ops.contains(*c) => { self.at += 1; Some(*c) }
            _ => None,
        }
    }
    fn sum(&mut self) -> Option<Decimal> {
        let mut left = self.product()?.0;
        while let Some(op) = self.eat("+-") {
            let (right, percent) = self.product()?;
            // 与计算器一致：200+10% 得 220
            let right = if percent { left.checked_mul(right)? } else { right };
            left = if op == '+' { left.checked_add(right)? } else { left.checked_sub(right)? };
        }
        Some(left)
    }
    /// 第二项：整个乘积就是一个百分数
    fn product(&mut self) -> Option<(Decimal, bool)> {
        let (mut left, mut percent) = self.signed()?;
        while let Some(op) = self.eat("*/") {
            let (right, _) = self.signed()?;
            percent = false;
            left = if op == '*' { left.checked_mul(right)? } else { left.checked_div(right)? };
        }
        Some((left, percent))
    }
    fn signed(&mut self) -> Option<(Decimal, bool)> {
        let mut negative = false;
        while let Some(op) = self.eat("+-") { negative ^= op == '-'; }
        let (v, percent) = self.power()?;
        Some((if negative { -v } else { v }, percent))
    }
    fn power(&mut self) -> Option<(Decimal, bool)> {
        let base = self.atom()?;
        let v = if self.eat("^").is_some() {
            self.depth += 1;
            if self.depth > 50 { return None; }
            let exp = self.signed()?.0; // 右结合：2^3^2 = 2^9
            self.depth -= 1;
            if exp.abs() > Decimal::from(1000) { return None; }
            match exp.to_i64().filter(|_| exp.is_integer()) {
                Some(n) => base.checked_powi(n)?,
                None if base.is_sign_negative() => return None,
                None => base.checked_powd(exp)?,
            }
        } else { base };
        if self.eat("%").is_some() { Some((v.checked_div(Decimal::ONE_HUNDRED)?, true)) } else { Some((v, false)) }
    }
    fn atom(&mut self) -> Option<Decimal> {
        if self.eat("(").is_some() {
            self.depth += 1;
            if self.depth > 50 { return None; }
            let v = self.sum()?;
            self.depth -= 1;
            let _ = self.eat(")"); // 还没输完右括号时也先给出结果
            return Some(v);
        }
        match self.list.get(self.at) { Some(Token::Num(n)) => { self.at += 1; Some(*n) } _ => None }
    }
}

// ---- 单位 ----

/// （类别，显示名，换成基准单位的倍数，写法）
const UNITS: &[(u8, &str, &str, &[&str])] = &[
    (0, "毫米", "0.001", &["mm", "毫米"]), (0, "厘米", "0.01", &["cm", "厘米", "公分"]), (0, "米", "1", &["m", "米"]),
    (0, "公里", "1000", &["km", "公里", "千米"]), (0, "里", "500", &["里", "华里"]),
    (0, "英寸", "0.0254", &["in", "inch", "inches", "英寸", "寸"]), (0, "英尺", "0.3048", &["ft", "foot", "feet", "英尺"]),
    (0, "码", "0.9144", &["yd", "yard", "yards", "码"]), (0, "英里", "1609.344", &["mi", "mile", "miles", "英里"]),
    (1, "毫克", "0.001", &["mg", "毫克"]), (1, "克", "1", &["g", "克"]), (1, "公斤", "1000", &["kg", "公斤", "千克"]),
    (1, "吨", "1000000", &["t", "吨"]), (1, "斤", "500", &["斤"]), (1, "两", "50", &["两"]),
    (1, "磅", "453.59237", &["lb", "lbs", "pound", "pounds", "磅"]), (1, "盎司", "28.349523125", &["oz", "盎司"]),
    // 数据量：KB 按 1000，KiB 按 1024
    (2, "B", "1", &["b", "byte", "bytes", "字节"]),
    (2, "KB", "1000", &["kb", "k"]), (2, "MB", "1000000", &["mb"]), (2, "GB", "1000000000", &["gb"]), (2, "TB", "1000000000000", &["tb"]),
    (2, "KiB", "1024", &["kib"]), (2, "MiB", "1048576", &["mib"]), (2, "GiB", "1073741824", &["gib"]), (2, "TiB", "1099511627776", &["tib"]),
    (3, "秒", "1", &["s", "sec", "秒"]), (3, "分钟", "60", &["min", "mins", "分钟", "分"]),
    (3, "小时", "3600", &["h", "hr", "hour", "hours", "小时"]), (3, "天", "86400", &["d", "day", "days", "天"]),
    (4, "平方米", "1", &["m2", "㎡", "平方米", "平米", "平"]), (4, "公顷", "10000", &["ha", "公顷"]),
    (4, "平方英尺", "0.09290304", &["sqft", "平方英尺"]), (4, "坪", "3.305785124", &["坪"]),
    (5, "毫升", "0.001", &["ml", "毫升"]), (5, "升", "1", &["l", "升"]), (5, "加仑", "3.785411784", &["gal", "加仑"]),
    (6, "°C", "0", &["c", "°c", "℃", "摄氏度"]), (6, "°F", "1", &["f", "°f", "℉", "华氏度"]),
];
const JOIN: &[&str] = &["换算成", "等于多少", "是多少", "转换", "to", "in", "->", "→", ">", "=", "转", "换", "成", "到"];

/// “10 公里 转 英里”“5kg lb”“100f c”。必须写出目标单位，免得和搜索混淆。
fn convert(text: &str) -> Option<Answer> {
    let digits = text.find(|c: char| !(c.is_ascii_digit() || ".,-".contains(c)))?;
    let value = Decimal::from_str(&text[..digits].replace(',', "")).ok()?;
    let rest = text[digits..].trim();
    // 单位有长有短（m / mm / mi），剩下的部分也要能对上才算
    for from in UNITS {
        for name in from.3 {
            let Some(tail) = rest.strip_prefix(name) else { continue };
            let tail = tail.trim();
            let targets = std::iter::once(tail).chain(JOIN.iter().filter_map(|j| tail.strip_prefix(j).map(str::trim)));
            for target in targets {
                let Some(to) = UNITS.iter().find(|u| u.0 == from.0 && u.3.contains(&target)) else { continue };
                if to.1 == from.1 { continue; }
                let v = if from.0 == 6 {
                    let (nine, five, base) = (Decimal::from(9), Decimal::from(5), Decimal::from(32));
                    if from.2 == "0" { value.checked_mul(nine)? / five + base } else { (value - base).checked_mul(five)? / nine }
                } else {
                    value.checked_mul(Decimal::from_str(from.2).ok()?)?.checked_div(Decimal::from_str(to.2).ok()?)?
                };
                return Some(finish(format!("{} {}", value.normalize(), from.1), v.round_dp(6), to.1));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn calc(text: &str) -> Option<String> { answer(text).map(|a| a.display) }

    #[test]
    fn arithmetic() {
        for (text, want) in [
            ("0.1+0.2", "0.3"), ("1+2*3", "7"), ("(1+2)*3", "9"), ("2^10", "1,024"), ("2**3", "8"), ("2^3^2", "512"), ("-2^2", "-4"),
            ("10/4", "2.5"), ("1/3", "0.3333333333"), ("1280.5*3=", "3,841.5"), ("1,280.50 × 3", "3,841.5"), ("（1＋2）×3", "9"),
            ("200+10%", "220"), ("200-10%", "180"), ("200*10%", "20"), ("50%+1", "1.5"), ("3x4", "12"), ("5*-3", "-15"), ("(1+2", "3"),
            ("1/1000000000000", "0.000000000001"), ("4^0.5", "2"), ("123456789*987654321", "121,932,631,112,635,269"), ("1-1", "0"),
        ] { assert_eq!(calc(text).as_deref(), Some(want), "{text}"); }
    }

    #[test]
    fn ignores_things_that_are_not_formulas() {
        for text in ["", "123", "-5", "(5)", "2026-12-29", "138-1234-5678", "report", "1+", "1/0", "a+b", "9^9999", "..", "3.4.5+1", "x", "c++", "-", "99999999999999999999*99999999999999999999"] {
            assert_eq!(calc(text), None, "{text}");
        }
    }

    #[test]
    fn formula_is_readable() { assert_eq!(answer("-1+2*(3-4)").unwrap().formula, "-1 + 2 × (3 - 4)"); }

    #[test]
    fn result_has_no_separators() { assert_eq!(answer("1000*1000").unwrap().result, "1000000"); }

    #[test]
    fn units() {
        for (text, want) in [
            ("10km mi", "6.213712 英里"), ("10 公里转英里", "6.213712 英里"), ("5 kg to lb", "11.023113 磅"), ("100f c", "37.777778 °C"),
            ("-40c to f", "-40 °F"), ("1gb mib", "953.674316 MiB"), ("10 cm in in", "3.937008 英寸"), ("3斤 公斤", "1.5 公斤"),
            ("90 min h", "1.5 小时"), ("1m mm", "1,000 毫米"), ("100平方米 坪", "30.25 坪"),
        ] { assert_eq!(calc(text).as_deref(), Some(want), "{text}"); }
        for text in ["10km", "10 km kg", "5 m m", "km mi", "3d printer"] { assert_eq!(calc(text), None, "{text}"); }
    }
}
