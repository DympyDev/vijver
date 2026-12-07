//! The launcher's matching (fuzzy, with frecency) and maths (the calculator).

use crate::services::apps::Use;

// ---------- fuzzy (fzf-style, for a few hundred items) ----------

fn is_word_sep(c: char) -> bool {
    c.is_whitespace() || "-_.()&+/".contains(c)
}

/// exact > prefix > word prefix > initials ("vsc" → Visual Studio Code) > substring >
/// in-order subsequence. -1 = no match.
pub fn score(query: &str, text: &str) -> f32 {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 0.0;
    }
    score_lower(&q, text)
}

fn score_lower(q: &str, text: &str) -> f32 {
    let t = text.to_lowercase();
    let len = t.chars().count() as f32;
    if t == q {
        return 1000.0;
    }
    if t.starts_with(q) {
        return 900.0 - len * 0.5;
    }
    if t.split(is_word_sep).any(|w| !w.is_empty() && w.starts_with(q)) {
        return 800.0 - len * 0.5;
    }
    // Camel humps count as word starts too ("GitKraken" → "gk").
    let mut initials = String::new();
    for w in text.split(is_word_sep).filter(|w| !w.is_empty()) {
        let mut chars = w.chars();
        if let Some(first) = chars.next() {
            for lc in first.to_lowercase() {
                initials.push(lc);
            }
            for ch in chars {
                if ch.is_uppercase() {
                    for lc in ch.to_lowercase() {
                        initials.push(lc);
                    }
                }
            }
        }
    }
    if initials.starts_with(q) {
        return 700.0 - len * 0.5;
    }
    if let Some(at) = t.find(q) {
        return 600.0 - t[..at].chars().count() as f32 - len * 0.1;
    }
    let mut t_chars = t.chars().enumerate();
    let (mut gaps, mut last) = (0usize, None::<usize>);
    for ch in q.chars().filter(|c| *c != ' ') {
        let Some((found, _)) = t_chars.find(|(_, c)| *c == ch) else { return -1.0 };
        if let Some(l) = last {
            gaps += found - l - 1;
        }
        last = Some(found);
    }
    (400.0 - gaps as f32 * 6.0 - len * 0.1).max(1.0)
}

/// Every space-separated term must match; the item scores its weakest term.
pub fn score_all(query: &str, fields: &[&str]) -> f32 {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 0.0;
    }
    let best = |term: &str| fields.iter().filter(|f| !f.is_empty()).map(|f| score_lower(term, f)).fold(-1.0f32, f32::max);
    let whole = best(&q);
    if whole >= 0.0 {
        return whole + 50.0;
    }
    let mut worst = f32::INFINITY;
    for term in q.split_whitespace() {
        let b = best(term);
        if b < 0.0 {
            return -1.0;
        }
        worst = worst.min(b);
    }
    worst
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Frecency bonus from the launch history, given a pre-fetched Unix timestamp `now`.
pub fn boost_at(usage: Option<&Use>, now: u64) -> f32 {
    let Some(u) = usage else { return 0.0 };
    let age_days = now.saturating_sub(u.last) as f32 / 86_400.0;
    let recency = if age_days < 1.0 { 40.0 } else if age_days < 7.0 { 20.0 } else if age_days < 30.0 { 8.0 } else { 0.0 };
    ((u.count as f32) + 1.0).log2() * 30.0 + recency
}

/// Frecency bonus from the launch history.
#[allow(dead_code)]
pub fn boost(usage: Option<&Use>) -> f32 {
    boost_at(usage, now_secs())
}

// ---------- calculator ----------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Op(char),
    Id(String),
}

fn tokenize(src: &str) -> Option<Vec<Tok>> {
    let s: String = src.replace('×', "*").replace('÷', "/");
    // "," as decimal separator between digits (Dutch keyboards).
    let chars: Vec<char> = s.chars().collect();
    let s: String = chars
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let digit = |j: usize| chars.get(j).is_some_and(|c| c.is_ascii_digit());
            if *c == ',' && i > 0 && digit(i - 1) && digit(i + 1) { '.' } else { *c }
        })
        .collect();
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            // An exponent: e, an optional sign, digits.
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            out.push(Tok::Num(chars[start..i].iter().collect::<String>().parse().ok()?));
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Tok::Id(chars[start..i].iter().collect::<String>().to_lowercase()));
        } else if "+-*/%^()".contains(c) {
            out.push(Tok::Op(c));
            i += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

fn func(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "sqrt" => f64::sqrt,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "abs" => f64::abs,
        "log" => f64::log10,
        "ln" => f64::ln,
        "round" => f64::round,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        _ => return None,
    })
}

struct Parser {
    toks: Vec<Tok>,
    i: usize,
}

impl Parser {
    fn eat(&mut self, op: char) -> bool {
        if self.toks.get(self.i) == Some(&Tok::Op(op)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    // expr := term (('+'|'-') term)*   term := power (('*'|'/'|'%') power)*
    // power := unary ('^' power)?      unary := '-' unary | primary
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat('+') {
                v += self.term()?;
            } else if self.eat('-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        loop {
            if self.eat('*') {
                v *= self.power()?;
            } else if self.eat('/') {
                v /= self.power()?;
            } else if self.eat('%') {
                v %= self.power()?;
            } else {
                return Some(v);
            }
        }
    }
    fn power(&mut self) -> Option<f64> {
        let b = self.unary()?;
        if self.eat('^') { Some(b.powf(self.power()?)) } else { Some(b) }
    }
    fn unary(&mut self) -> Option<f64> {
        if self.eat('-') {
            return Some(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.primary()
    }
    fn primary(&mut self) -> Option<f64> {
        let t = self.toks.get(self.i)?.clone();
        self.i += 1;
        match t {
            Tok::Num(v) => Some(v),
            Tok::Op('(') => {
                let v = self.expr()?;
                self.eat(')').then_some(v)
            }
            Tok::Id(id) => match id.as_str() {
                "pi" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                other => Some(func(other)?(self.primary()?)),
            },
            _ => None,
        }
    }
}

/// `+ - * / % ^`, parentheses, sqrt/sin/cos/tan/log/ln/abs/round/floor/ceil, pi and e.
/// `None` unless the input is clearly a calculation (an operator or a function) and
/// parses fully.
pub fn calculate(input: &str) -> Option<f64> {
    let toks = tokenize(input)?;
    if toks.len() < 2 {
        return None;
    }
    let maths = toks.iter().any(|t| match t {
        Tok::Op(c) => *c != '(' && *c != ')',
        Tok::Id(id) => func(id).is_some(),
        _ => false,
    });
    if !maths {
        return None;
    }
    let mut p = Parser { toks, i: 0 };
    let v = p.expr()?;
    (p.i == p.toks.len() && v.is_finite()).then_some(v)
}

/// Up to 12 significant digits, no grouping, trailing zeros dropped.
pub fn format_number(v: f64) -> String {
    let s = format!("{:.*e}", 11, v);
    let rounded: f64 = s.parse().unwrap_or(v);
    let mut out = format!("{rounded:.10}");
    if out.contains('.') {
        out = out.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if out == "-0" { "0".into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates() {
        assert_eq!(calculate("1+2*3"), Some(7.0));
        assert_eq!(calculate("(1+2)*3"), Some(9.0));
        assert_eq!(calculate("2^3^2"), Some(512.0));
        assert_eq!(calculate("1,5*2"), Some(3.0));
        assert_eq!(calculate("sqrt 16"), Some(4.0));
        assert_eq!(calculate("-3+1"), Some(-2.0));
        assert_eq!(calculate("1e3/4"), Some(250.0));
        assert_eq!(calculate("firefox"), None);
        assert_eq!(calculate("42"), None);
        assert_eq!(calculate("1+"), None);
        assert_eq!(calculate("1/0"), None);
    }

    #[test]
    fn formats() {
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(7.0), "7");
        assert_eq!(format_number(1.0 / 3.0), "0.3333333333");
    }

    #[test]
    fn scores() {
        assert!(score("vsc", "Visual Studio Code") > 0.0);
        assert!(score("chr", "Google Chrome") > 0.0);
        assert!(score("gk", "GitKraken") >= 699.0 - 10.0);
        assert!(score("code", "Code") > score("code", "Visual Studio Code"));
        assert_eq!(score("zzz", "Chrome"), -1.0);
        assert!(score_all("studio code", &["Visual Studio Code"]) > 0.0);
    }
}
