//! String-level helpers, free of `proc_macro` so they can be unit tested.

/// Decodes the source text of a string literal (`"..."` or `r#"..."#`).
/// Returns `None` for anything else (byte/C strings, suffixes, malformed escapes).
pub fn unescape(repr: &str) -> Option<String> {
    if let Some(rest) = repr.strip_prefix('r') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        let body = rest[hashes..].strip_prefix('"')?;
        let value = body.strip_suffix(&rest[..hashes])?.strip_suffix('"')?;
        return Some(value.to_owned());
    }
    let body = repr.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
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
    }
    Some(out)
}

/// Whether a format string piece is plain text: no placeholders, only `{{`/`}}` escapes.
/// Plain pieces can be copied into the generated format string as they are.
pub fn is_plain(piece: &str) -> bool {
    !piece
        .replace("{{", "")
        .replace("}}", "")
        .contains(['{', '}'])
}

/// `[[fill]align][sign]['#']['0'][width]['.' precision][type]`, per `std::fmt`.
pub fn is_valid_spec(spec: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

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
            ":>5",
        ] {
            assert!(is_valid_spec(ok), "{ok:?}");
        }
        for bad in [" u8| x", "?x", ".", "5 ", ">5 ", "{1", ",.2"] {
            assert!(!is_valid_spec(bad), "{bad:?}");
        }
    }

    #[test]
    fn plain_pieces() {
        for plain in ["", "max=", " sum ", "{{literal}}", "a}}b{{"] {
            assert!(is_plain(plain), "{plain:?}");
        }
        for placeholder in ["{x}", "{}", "{:?}", "a{{b}c", "}", "{"] {
            assert!(!is_plain(placeholder), "{placeholder:?}");
        }
    }

    #[test]
    fn unescaping() {
        assert_eq!(
            unescape(r#""a\n\t\\\"\x41\u{1F600}\u{0_041}""#).unwrap(),
            "a\n\t\\\"A😀A"
        );
        assert_eq!(unescape("\"a\\\n    b\"").unwrap(), "ab");
        assert_eq!(unescape(r###"r#"a"b\n"#"###).unwrap(), r#"a"b\n"#);
        assert_eq!(unescape(r#"r"x""#).unwrap(), "x");
        assert!(unescape(r#"b"x""#).is_none());
        assert!(unescape(r#""x"suffix"#).is_none());
    }
}
