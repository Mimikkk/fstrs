//! String-level logic: literal unescaping, placeholder rewriting and format-spec validation.
//! Free of `proc_macro` so it can be unit tested.

use std::fmt::Write;

/// Name prefix of the generated named arguments.
pub const PREFIX: &str = "__fstrs_";

pub struct Rewrite {
    /// Format string with every expression placeholder replaced by `{__fstrs_N:spec}`.
    pub format: String,
    /// The expressions, in placeholder order.
    pub exprs: Vec<Expr>,
}

pub struct Expr {
    pub text: String,
    /// Byte offset of `text` in the format string.
    #[cfg_attr(not(feature = "nightly"), allow(dead_code))]
    pub start: usize,
    /// Byte offsets of the placeholder's `{` and `}` (used by the editor tooling).
    #[allow(dead_code)]
    pub open: usize,
    #[allow(dead_code)]
    pub close: usize,
}

/// Rewrites the placeholders that hold expressions. Placeholders std already understands
/// (`{}`, `{0}`, `{name}`) are left untouched. Returns `None` when nothing needs rewriting.
pub fn rewrite(src: &str) -> Result<Option<Rewrite>, String> {
    let bytes = src.as_bytes();
    let mut format = String::new();
    let mut exprs = Vec::new();
    let mut copied = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' if bytes.get(i + 1) == Some(&b'{') => i += 2,
            b'{' => {
                let placeholder = scan_placeholder(src, i + 1)?;
                if !is_native(placeholder.arg) {
                    if placeholder.has_comma {
                        return Err(format!(
                            "`{}` has a top-level comma; wrap it in parentheses to format a tuple",
                            placeholder.arg.trim()
                        ));
                    }
                    let expr = placeholder.arg.trim();
                    let start = i + 1 + placeholder.arg.len() - placeholder.arg.trim_start().len();
                    if expr.is_empty() {
                        return Err("empty expression in placeholder".into());
                    }
                    format.push_str(&src[copied..i]);
                    write!(format, "{{{PREFIX}{}", exprs.len()).unwrap();
                    if let Some(spec) = placeholder.spec {
                        format.push(':');
                        format.push_str(spec);
                    }
                    format.push('}');
                    exprs.push(Expr {
                        text: expr.to_owned(),
                        start,
                        open: i,
                        close: placeholder.end,
                    });
                    copied = placeholder.end + 1;
                }
                i = placeholder.end + 1;
            }
            _ => i += 1,
        }
    }
    if exprs.is_empty() {
        return Ok(None);
    }
    format.push_str(&src[copied..]);
    Ok(Some(Rewrite { format, exprs }))
}

struct Placeholder<'a> {
    arg: &'a str,
    spec: Option<&'a str>,
    /// Index of the closing `}` in the whole string.
    end: usize,
    /// Whether `arg` contains a comma outside any brackets.
    has_comma: bool,
}

/// Scans a placeholder whose body starts at `start` (just after `{`). Brackets, strings and
/// char literals inside the expression are skipped. The first top-level single `:` followed
/// by a valid format spec up to the next `}` ends the expression.
fn scan_placeholder(src: &str, start: usize) -> Result<Placeholder<'_>, String> {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut has_comma = false;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth > 0 => depth -= 1,
            b')' | b']' => return Err(format!("unmatched `{}` in placeholder", bytes[i] as char)),
            b'}' => {
                return Ok(Placeholder {
                    arg: &src[start..i],
                    spec: None,
                    end: i,
                    has_comma,
                })
            }
            b':' if bytes.get(i + 1) == Some(&b':') => i += 1,
            b':' if depth == 0 => {
                if let Some(len) = src[i + 1..].find('}') {
                    let spec = &src[i + 1..i + 1 + len];
                    if is_valid_spec(spec) {
                        return Ok(Placeholder {
                            arg: &src[start..i],
                            spec: Some(spec),
                            end: i + 1 + len,
                            has_comma,
                        });
                    }
                }
            }
            b',' if depth == 0 => has_comma = true,
            b'"' => {
                i = skip_string(bytes, i + 1)?;
                continue;
            }
            b'r' if is_raw_prefix(bytes, start, i) => {
                if let Some(next) = skip_raw_string(bytes, i + 1)? {
                    i = next;
                    continue;
                }
            }
            b'\'' => {
                i = skip_char_or_lifetime(src, i);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    Err("unterminated placeholder: missing `}`".into())
}

/// Returns the index after the closing quote of a string whose body starts at `i`.
fn skip_string(bytes: &[u8], mut i: usize) -> Result<usize, String> {
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err("unterminated string literal in placeholder".into())
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// Whether the `r` at `i` starts a token (`r"`, `br"`, `cr"`), rather than ending an identifier.
fn is_raw_prefix(bytes: &[u8], start: usize, i: usize) -> bool {
    let starts_token = |at: usize| at == start || !is_ident_byte(bytes[at - 1]);
    starts_token(i) || (matches!(bytes[i - 1], b'b' | b'c') && starts_token(i - 1))
}

/// `i` points just after `r`. Returns `None` if this is not a raw string (e.g. raw identifier
/// `r#type`), otherwise the index after the closing delimiter.
fn skip_raw_string(bytes: &[u8], i: usize) -> Result<Option<usize>, String> {
    let hashes = bytes[i..].iter().take_while(|&&b| b == b'#').count();
    if bytes.get(i + hashes) != Some(&b'"') {
        return Ok(None);
    }
    let body = i + hashes + 1;
    let closes_at = |at: usize| {
        bytes[at] == b'"'
            && bytes.len() > at + hashes
            && bytes[at + 1..=at + hashes].iter().all(|&b| b == b'#')
    };
    match (body..bytes.len()).find(|&at| closes_at(at)) {
        Some(at) => Ok(Some(at + 1 + hashes)),
        None => Err("unterminated raw string literal in placeholder".into()),
    }
}

/// `i` points at `'`. Skips a char literal, or just the quote of a lifetime/label.
fn skip_char_or_lifetime(src: &str, i: usize) -> usize {
    let bytes = src.as_bytes();
    if bytes.get(i + 1) == Some(&b'\\') {
        // Escaped char: skip the escaped character (may itself be `'`), then up to the quote.
        return match src.get(i + 3..).and_then(|rest| rest.find('\'')) {
            Some(off) => i + 3 + off + 1,
            None => bytes.len(),
        };
    }
    match src[i + 1..].chars().next() {
        Some(c) if bytes.get(i + 1 + c.len_utf8()) == Some(&b'\'') => i + 2 + c.len_utf8(),
        _ => i + 1,
    }
}

/// Arguments std formatting macros resolve on their own.
fn is_native(arg: &str) -> bool {
    arg.is_empty() || arg.bytes().all(|b| b.is_ascii_digit()) || is_plain_ident(arg)
}

fn is_plain_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
        && s != "_"
        && !KEYWORDS.contains(&s)
}

const KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// `[[fill]align][sign]['#']['0'][width]['.' precision][type]`, per `std::fmt`.
fn is_valid_spec(spec: &str) -> bool {
    let chars: Vec<char> = spec.chars().collect();
    let is_align = |c: Option<&char>| matches!(c, Some('<' | '^' | '>'));
    let mut i = if is_align(chars.get(1)) {
        2
    } else if is_align(chars.first()) {
        1
    } else {
        0
    };
    if matches!(chars.get(i), Some('+' | '-')) {
        i += 1;
    }
    if chars.get(i) == Some(&'#') {
        i += 1;
    }
    if chars.get(i) == Some(&'0') && chars.get(i + 1) != Some(&'$') {
        i += 1;
    }
    i = skip_count(&chars, i);
    if chars.get(i) == Some(&'.') {
        i += 1;
        if chars.get(i) == Some(&'*') {
            i += 1;
        } else {
            let after = skip_count(&chars, i);
            if after == i {
                return false;
            }
            i = after;
        }
    }
    let ty: String = chars[i..].iter().collect();
    matches!(ty.as_str(), "" | "?" | "x?" | "X?") || is_spec_ident(&ty)
}

fn is_spec_ident(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// Skips a width/precision count: `integer`, `integer$` or `identifier$`.
fn skip_count(chars: &[char], i: usize) -> usize {
    let digits = chars[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        return i + digits + usize::from(chars.get(i + digits) == Some(&'$'));
    }
    let ident = chars[i..]
        .iter()
        .take_while(|c| **c == '_' || c.is_ascii_alphanumeric())
        .count();
    if ident > 0 && chars.get(i + ident) == Some(&'$') {
        return i + ident + 1;
    }
    i
}

/// A decoded string literal.
pub struct Unescaped {
    pub value: String,
    /// `offsets[i]` is the byte offset, in the literal's source text, of the character that
    /// produced byte `i` of `value`. A final extra entry points at the closing quote.
    pub offsets: Vec<usize>,
}

/// Decodes the source text of a string literal (`"..."` or `r#"..."#`).
/// Returns `None` for anything else (byte/C strings, suffixes, malformed escapes).
pub fn unescape(repr: &str) -> Option<Unescaped> {
    if let Some(rest) = repr.strip_prefix('r') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        let body = rest[hashes..].strip_prefix('"')?;
        let value = body.strip_suffix(&rest[..hashes])?.strip_suffix('"')?;
        let prefix = 2 + hashes;
        let offsets = (prefix..=prefix + value.len()).collect();
        return Some(Unescaped {
            value: value.to_owned(),
            offsets,
        });
    }
    let body = repr.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(body.len());
    let mut offsets = Vec::with_capacity(body.len() + 1);
    let mut chars = body.chars();
    loop {
        let at = 1 + body.len() - chars.as_str().len();
        let Some(c) = chars.next() else { break };
        if c != '\\' {
            out.push(c);
            offsets.extend(std::iter::repeat_n(at, c.len_utf8()));
            continue;
        }
        let decoded = match chars.next()? {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '0' => '\0',
            c @ ('\\' | '\'' | '"') => c,
            'x' => {
                let hex: String = chars.by_ref().take(2).collect();
                char::from(u8::from_str_radix(&hex, 16).ok().filter(|b| b.is_ascii())?)
            }
            'u' => {
                let rest = chars.as_str().strip_prefix('{')?;
                let close = rest.find('}')?;
                let hex = rest[..close].replace('_', "");
                chars = rest[close + 1..].chars();
                char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?
            }
            '\n' => {
                chars = chars
                    .as_str()
                    .trim_start_matches([' ', '\t', '\n', '\r'])
                    .chars();
                continue;
            }
            _ => return None,
        };
        out.push(decoded);
        offsets.extend(std::iter::repeat_n(at, decoded.len_utf8()));
    }
    offsets.push(repr.len() - 1);
    Some(Unescaped {
        value: out,
        offsets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rw(src: &str) -> (String, Vec<String>) {
        match rewrite(src).unwrap() {
            Some(r) => (r.format, r.exprs.into_iter().map(|e| e.text).collect()),
            None => (src.to_owned(), vec![]),
        }
    }

    #[test]
    fn native_placeholders_untouched() {
        for src in [
            "",
            "plain",
            "{}",
            "{0}",
            "{x}",
            "{x:?}",
            "{x:>w$}",
            "{{x+1}}",
            "{} {name:#x}",
        ] {
            assert!(rewrite(src).unwrap().is_none(), "{src}");
        }
    }

    #[test]
    fn expressions() {
        assert_eq!(
            rw("{grid[i][j]}"),
            ("{__fstrs_0}".into(), vec!["grid[i][j]".into()])
        );
        assert_eq!(
            rw("a{x + 1:>5}b{y}c{z.len()}"),
            (
                "a{__fstrs_0:>5}b{y}c{__fstrs_1}".into(),
                vec!["x + 1".into(), "z.len()".into()],
            )
        );
        assert_eq!(rw("{self}{true}").1, ["self", "true"]);
        assert_eq!(rw("{r#type}").1, ["r#type"]);
    }

    #[test]
    fn colons() {
        assert_eq!(rw("{a::b::C}").1, ["a::b::C"]);
        assert_eq!(
            rw("{size_of::<u8>():?}"),
            ("{__fstrs_0:?}".into(), vec!["size_of::<u8>()".into()])
        );
        assert_eq!(
            rw("{x as u8:#04x}"),
            ("{__fstrs_0:#04x}".into(), vec!["x as u8".into()])
        );
        assert_eq!(
            rw("{S { a: 1 }:?}"),
            ("{__fstrs_0:?}".into(), vec!["S { a: 1 }".into()])
        );
        assert_eq!(rw("{(|x: u8| x)(1)}").1, ["(|x: u8| x)(1)"]);
        assert_eq!(rw("{v.len():*^9}").0, "{__fstrs_0:*^9}");
        assert_eq!(rw("{a.b:.prec$e}").0, "{__fstrs_0:.prec$e}");
    }

    #[test]
    fn literals_inside_expressions() {
        assert_eq!(rw(r#"{m["}"]}"#).1, [r#"m["}"]"#]);
        assert_eq!(rw(r#"{f("a\"}")}"#).1, [r#"f("a\"}")"#]);
        assert_eq!(rw(r##"{f(r#"}"#)}"##).1, [r##"f(r#"}"#)"##]);
        assert_eq!(rw("{c == '}'}").1, ["c == '}'"]);
        assert_eq!(rw(r"{c == '\''}").1, [r"c == '\''"]);
        assert_eq!(rw("{s.split(':').count()}").1, ["s.split(':').count()"]);
        assert_eq!(rw("{if a { 1 } else { 2 }}").1, ["if a { 1 } else { 2 }"]);
        assert_eq!(rw("{f::<'static>()}").1, ["f::<'static>()"]);
        assert_eq!(rw("{r.max(br)}").1, ["r.max(br)"]);
    }

    #[test]
    fn errors() {
        assert!(rewrite("{a, b}").is_err());
        assert!(rewrite("{x + 1").is_err());
        assert!(rewrite("{ }").is_err());
        assert!(rewrite("{a)}").is_err());
        assert!(rewrite("{(a, b):?}").unwrap().is_some());
    }

    #[test]
    fn specs() {
        for ok in [
            "",
            "?",
            "#?",
            "x?",
            ">5",
            "*^9",
            "+.3",
            "08.2e",
            "0$",
            "w$.p$",
            ".*",
            "<",
            "#010b",
            "-^+#0w$.3$x?",
        ] {
            assert!(is_valid_spec(ok), "{ok:?}");
        }
        for bad in [" u8| x", "?x", ".", "5 ", "{1"] {
            assert!(!is_valid_spec(bad), "{bad:?}");
        }
    }

    #[test]
    fn expression_offsets() {
        let r = rewrite("ab{ x + 1 :>3}{y}{z.w}").unwrap().unwrap();
        let starts: Vec<usize> = r.exprs.iter().map(|e| e.start).collect();
        assert_eq!(starts, [4, 18]);
    }

    #[test]
    fn unescaping() {
        let value = |repr: &str| unescape(repr).unwrap().value;
        assert_eq!(
            value(r#""a\n\t\\\"\x41\u{1F600}\u{0_041}""#),
            "a\n\t\\\"A😀A"
        );
        assert_eq!(value("\"a\\\n    b\""), "ab");
        assert_eq!(value(r###"r#"a"b\n"#"###), r#"a"b\n"#);
        assert_eq!(value(r#"r"x""#), "x");
        assert!(unescape(r#"b"x""#).is_none());
        assert!(unescape(r#""x"suffix"#).is_none());
    }

    #[test]
    fn unescape_offsets() {
        // `"a\nb😀"`: a@1, \n@2, b@4, 😀@5 (4 bytes), closing quote @9.
        let decoded = unescape(r#""a\nb😀""#).unwrap();
        assert_eq!(decoded.offsets, [1, 2, 4, 5, 5, 5, 5, 9]);
        let raw = unescape(r##"r#"ab"#"##).unwrap();
        assert_eq!(raw.offsets, [3, 4, 5]);
    }
}
