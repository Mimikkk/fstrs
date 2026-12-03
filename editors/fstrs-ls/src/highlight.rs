//! Finds fstrs macro calls in Rust source and classifies the tokens inside their placeholders.

/// The same placeholder parser the macro uses, so both always agree on what is an expression.
#[allow(dead_code)]
#[path = "../../../src/parse.rs"]
mod parse;

/// Token types, in legend order. Names match rust-analyzer's, so editor themes colour them
/// the same way as the rest of the code.
pub const TOKEN_TYPES: &[&str] = &[
    "variable",
    "property",
    "method",
    "function",
    "macro",
    "namespace",
    "type",
    "keyword",
    "selfKeyword",
    "boolean",
    "number",
    "string",
    "character",
    "lifetime",
    "operator",
    "formatSpecifier",
    "parenthesis",
    "bracket",
    "brace",
    "dot",
    "colon",
    "comma",
    "punctuation",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Variable,
    Property,
    Method,
    Function,
    Macro,
    Namespace,
    Type,
    Keyword,
    SelfKeyword,
    Boolean,
    Number,
    String,
    Character,
    Lifetime,
    Operator,
    FormatSpecifier,
    Parenthesis,
    Bracket,
    Brace,
    Dot,
    Colon,
    Comma,
    Punctuation,
}

impl Kind {
    /// Index into [`TOKEN_TYPES`].
    pub fn index(self) -> u32 {
        self as u32
    }
}

/// A highlighted byte range of the document.
#[derive(Debug, PartialEq, Eq)]
pub struct Highlight {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// fstrs macros and how many arguments come before their format string.
/// Keep in sync with `forward!` in the crate's `src/lib.rs`.
const MACROS: &[(&str, usize)] = &[
    ("f", 0),
    ("format", 0),
    ("print", 0),
    ("println", 0),
    ("eprint", 0),
    ("eprintln", 0),
    ("format_args", 0),
    ("write", 1),
    ("writeln", 1),
    ("panic", 0),
    ("unreachable", 0),
    ("todo", 0),
    ("unimplemented", 0),
    ("assert", 1),
    ("debug_assert", 1),
    ("assert_eq", 2),
    ("assert_ne", 2),
    ("debug_assert_eq", 2),
    ("debug_assert_ne", 2),
];

/// Highlights for every expression placeholder of every fstrs macro call in `src`, sorted.
///
/// A call counts as fstrs when written as `fstrs::name!(..)`, or as a bare `name!(..)` in a
/// file that imports from fstrs (`use fstrs::...`).
pub fn highlights(src: &str) -> Vec<Highlight> {
    let imports_fstrs = src.contains("use fstrs");
    let tokens = lex(src);
    let mut out = Vec::new();
    for at in 0..tokens.len() {
        let Tok::Ident = tokens[at].kind else {
            continue;
        };
        let name = tokens[at].text(src);
        let Some(&(_, prefix_args)) = MACROS.iter().find(|(macro_name, _)| *macro_name == name)
        else {
            continue;
        };
        let qualified = at >= 3
            && tokens[at - 1].is_punct(src, ':')
            && tokens[at - 2].is_punct(src, ':')
            && tokens[at - 3].text(src) == "fstrs";
        let bare = at == 0 || !tokens[at - 1].is_punct(src, ':');
        if !(qualified || bare && imports_fstrs) {
            continue;
        }
        if !tokens.get(at + 1).is_some_and(|t| t.is_punct(src, '!')) {
            continue;
        }
        if !matches!(tokens.get(at + 2).map(|t| t.kind), Some(Tok::Open)) {
            continue;
        }
        if let Some(literal) = format_string(&tokens, at + 3, prefix_args, src) {
            highlight_literal(src, literal, &mut out);
        }
    }
    out.sort_by_key(|h| h.start);
    out
}

/// The format string token: the first argument, or the one after `prefix_args` top-level commas.
fn format_string<'a>(
    tokens: &'a [Token],
    first: usize,
    prefix_args: usize,
    src: &str,
) -> Option<&'a Token> {
    let mut depth = 0usize;
    let mut commas = 0;
    let mut at = first;
    while commas < prefix_args {
        let token = tokens.get(at)?;
        match token.kind {
            Tok::Open => depth += 1,
            Tok::Close if depth == 0 => return None,
            Tok::Close => depth -= 1,
            _ if depth == 0 && token.is_punct(src, ',') => commas += 1,
            _ => {}
        }
        at += 1;
    }
    let token = tokens.get(at)?;
    matches!(token.kind, Tok::Str).then_some(token)
}

fn highlight_literal(src: &str, literal: &Token, out: &mut Vec<Highlight>) {
    let Some(decoded) = parse::unescape(literal.text(src)) else {
        return;
    };
    let Ok(Some(rewrite)) = parse::rewrite(&decoded.value) else {
        return;
    };
    // Value byte offset -> document byte offset.
    let at = |offset: usize| literal.start + decoded.offsets[offset];
    let mut push = |start: usize, end: usize, kind: Kind| {
        if start < end && !src[start..end].contains('\n') {
            out.push(Highlight { start, end, kind });
        }
    };
    for expr in &rewrite.exprs {
        push(at(expr.open), at(expr.open + 1), Kind::FormatSpecifier);
        let expr_tokens = lex(&expr.text);
        for (index, token) in expr_tokens.iter().enumerate() {
            let kind = classify(&expr.text, &expr_tokens, index);
            push(
                at(expr.start + token.start),
                at(expr.start + token.end),
                kind,
            );
        }
        // `:spec` (if any) through the closing `}`.
        let expr_end = expr.start + expr.text.len();
        let spec = &decoded.value[expr_end..expr.close];
        let spec_start = expr_end + spec.len() - spec.trim_start().len();
        push(at(spec_start), at(expr.close + 1), Kind::FormatSpecifier);
    }
}

fn classify(src: &str, tokens: &[Token], index: usize) -> Kind {
    let token = &tokens[index];
    let text = token.text(src);
    let prev_is = |c: char| index > 0 && tokens[index - 1].is_punct(src, c);
    let next = tokens.get(index + 1);
    let next_is = |c: char| next.is_some_and(|t| t.is_punct(src, c));
    match token.kind {
        Tok::Ident => match text {
            "self" => Kind::SelfKeyword,
            "true" | "false" => Kind::Boolean,
            _ if KEYWORDS.contains(&text) => Kind::Keyword,
            _ if next_is('!') => Kind::Macro,
            _ if next.is_some_and(|t| t.kind == Tok::Open && t.text(src) == "(") => {
                if prev_is('.') {
                    Kind::Method
                } else {
                    Kind::Function
                }
            }
            _ if prev_is('.') => Kind::Property,
            _ if text.starts_with(|c: char| c.is_ascii_uppercase()) => Kind::Type,
            _ if next_is(':') && tokens.get(index + 2).is_some_and(|t| t.is_punct(src, ':')) => {
                Kind::Namespace
            }
            _ => Kind::Variable,
        },
        Tok::Lifetime => Kind::Lifetime,
        Tok::Number if prev_is('.') => Kind::Property,
        Tok::Number => Kind::Number,
        Tok::Str => Kind::String,
        Tok::Char => Kind::Character,
        Tok::Open | Tok::Close => match text {
            "(" | ")" => Kind::Parenthesis,
            "[" | "]" => Kind::Bracket,
            _ => Kind::Brace,
        },
        Tok::Punct => match text {
            "." => Kind::Dot,
            ":" => Kind::Colon,
            "," => Kind::Comma,
            ";" | "#" | "$" => Kind::Punctuation,
            _ => Kind::Operator,
        },
    }
}

const KEYWORDS: &[&str] = &[
    "Self", "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "static", "struct", "super", "trait", "try", "type", "unsafe", "use", "where",
    "while", "yield",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    Ident,
    Lifetime,
    Number,
    /// A plain or raw string literal (the only kinds that can be format strings).
    Str,
    /// Char, byte, byte-string and C-string literals.
    Char,
    Open,
    Close,
    Punct,
}

#[derive(Debug)]
struct Token {
    kind: Tok,
    start: usize,
    end: usize,
}

impl Token {
    fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start..self.end]
    }

    fn is_punct(&self, src: &str, c: char) -> bool {
        self.kind == Tok::Punct && src[self.start..].starts_with(c)
    }
}

/// A forgiving Rust lexer: never fails, skips whitespace and comments.
fn lex(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let c = bytes[i];
        let kind = match c {
            _ if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i = src[i..].find('\n').map_or(bytes.len(), |n| i + n);
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i = skip_block_comment(bytes, i);
                continue;
            }
            b'"' => {
                i = skip_quoted(bytes, i + 1, b'"');
                Tok::Str
            }
            b'\'' => {
                let (end, kind) = char_or_lifetime(src, i);
                i = end;
                kind
            }
            b'(' | b'[' | b'{' => {
                i += 1;
                Tok::Open
            }
            b')' | b']' | b'}' => {
                i += 1;
                Tok::Close
            }
            b'0'..=b'9' => {
                i = skip_number(bytes, i);
                Tok::Number
            }
            _ if c == b'_' || c.is_ascii_alphabetic() || c >= 0x80 => {
                if let Some((end, kind)) = prefixed_literal(bytes, i) {
                    i = end;
                    kind
                } else {
                    if bytes[i..].starts_with(b"r#") {
                        i += 2;
                    }
                    i += src[i..]
                        .find(|ch: char| !(ch == '_' || ch.is_alphanumeric()))
                        .unwrap_or(src.len() - i);
                    Tok::Ident
                }
            }
            _ => {
                i += src[i..].chars().next().map_or(1, char::len_utf8);
                Tok::Punct
            }
        };
        tokens.push(Token {
            kind,
            start,
            end: i,
        });
    }
    tokens
}

fn skip_block_comment(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else if bytes[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    i
}

/// `i` is just after the opening quote. Returns the index after the closing quote.
fn skip_quoted(bytes: &[u8], mut i: usize, quote: u8) -> usize {
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b if b == quote => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

fn char_or_lifetime(src: &str, i: usize) -> (usize, Tok) {
    let bytes = src.as_bytes();
    if bytes.get(i + 1) == Some(&b'\\') {
        return (skip_quoted(bytes, i + 1, b'\''), Tok::Char);
    }
    if let Some(c) = src[i + 1..].chars().next() {
        if bytes.get(i + 1 + c.len_utf8()) == Some(&b'\'') {
            return (i + 2 + c.len_utf8(), Tok::Char);
        }
    }
    let ident = src[i + 1..]
        .find(|ch: char| !(ch == '_' || ch.is_alphanumeric()))
        .unwrap_or(src.len() - i - 1);
    (i + 1 + ident, Tok::Lifetime)
}

fn skip_number(bytes: &[u8], mut i: usize) -> usize {
    let digits = |i: usize| {
        bytes[i..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count()
    };
    i += digits(i);
    // Fractional part, but not a range (`1..2`) or a method call (`1.max(2)`).
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1 + digits(i + 1);
    }
    i
}

/// String-like literals that start with a letter: `r"..."`, `r#"..."#`, `b"..."`, `br"..."`,
/// `c"..."`, `cr"..."`, `b'x'`.
fn prefixed_literal(bytes: &[u8], i: usize) -> Option<(usize, Tok)> {
    let (prefix, raw) = match &bytes[i..] {
        [b'b' | b'c', b'r', ..] => (2, true),
        [b'r', ..] => (1, true),
        [b'b' | b'c', ..] => (1, false),
        _ => return None,
    };
    let kind = if bytes[i] == b'r' {
        Tok::Str
    } else {
        Tok::Char
    };
    let after = i + prefix;
    if !raw {
        return match bytes.get(after) {
            Some(b'"') => Some((skip_quoted(bytes, after + 1, b'"'), kind)),
            Some(b'\'') if bytes[i] == b'b' => Some((skip_quoted(bytes, after + 1, b'\''), kind)),
            _ => None,
        };
    }
    let hashes = bytes[after..].iter().take_while(|&&b| b == b'#').count();
    if bytes.get(after + hashes) != Some(&b'"') {
        return None;
    }
    let body = after + hashes + 1;
    let closing = [b"\"".as_slice(), &vec![b'#'; hashes]].concat();
    let end = bytes[body..]
        .windows(closing.len())
        .position(|w| w == closing.as_slice())
        .map_or(bytes.len(), |p| body + p + closing.len());
    Some((end, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Renders highlights as `text:kind` for readable assertions.
    fn show(src: &str) -> Vec<String> {
        highlights(src)
            .iter()
            .map(|h| format!("{}:{:?}", &src[h.start..h.end], h.kind))
            .collect()
    }

    #[test]
    fn method_chain_with_spec() {
        let src = r#"use fstrs::println; fn main() { println!("max={v.iter().max().unwrap():>5} sum={total}"); }"#;
        assert_eq!(
            show(src),
            [
                "{:FormatSpecifier",
                "v:Variable",
                ".:Dot",
                "iter:Method",
                "(:Parenthesis",
                "):Parenthesis",
                ".:Dot",
                "max:Method",
                "(:Parenthesis",
                "):Parenthesis",
                ".:Dot",
                "unwrap:Method",
                "(:Parenthesis",
                "):Parenthesis",
                ":>5}:FormatSpecifier",
            ]
        );
    }

    #[test]
    fn indexing_paths_and_literals() {
        let src =
            r#"fstrs::println!("{grid[i][j]} {std::cmp::max(a, 1)} {Foo::BAR} {s.0} {m[\"k\"]}");"#;
        let shown = show(src);
        for expected in [
            "grid:Variable",
            "[:Bracket",
            "i:Variable",
            "std:Namespace",
            "cmp:Namespace",
            "max:Function",
            "1:Number",
            "Foo:Type",
            "BAR:Type",
            "s:Variable",
            "0:Property",
            r#"\"k\":String"#,
        ] {
            assert!(
                shown.contains(&expected.to_owned()),
                "missing {expected} in {shown:?}"
            );
        }
    }

    #[test]
    fn escapes_map_to_source_positions() {
        let src = r#"fstrs::f!("\t{m[\"k\"].len()}");"#;
        let shown = show(src);
        assert!(shown.contains(&r#"\"k\":String"#.to_owned()), "{shown:?}");
        assert!(shown.contains(&"len:Method".to_owned()), "{shown:?}");
    }

    #[test]
    fn only_fstrs_calls() {
        assert!(
            show(r#"println!("{a.b}");"#).is_empty(),
            "std call in a file without fstrs"
        );
        assert!(
            show(r#"use fstrs::f; std::println!("{a.b}");"#).is_empty(),
            "explicit std path"
        );
        assert!(!show(r#"use fstrs::println; println!("{a.b}");"#).is_empty());
        assert!(
            show(r#"use fstrs::println; println!("{a} {0} {}", 1);"#).is_empty(),
            "native placeholders"
        );
        assert!(show(r#"// fstrs::f!("{a.b}")"#).is_empty(), "comment");
    }

    #[test]
    fn prefix_args() {
        let src = r#"use fstrs::*; write!(out, "{n * 2}"); assert_eq!(a, "x", "{v.len()}");"#;
        let shown = show(src);
        assert!(shown.contains(&"n:Variable".to_owned()), "{shown:?}");
        assert!(shown.contains(&"len:Method".to_owned()), "{shown:?}");
        assert!(!shown.iter().any(|s| s.starts_with("x")), "{shown:?}");
    }

    #[test]
    fn raw_strings() {
        let src = r##"fstrs::f!(r#"{m["}"]}"#);"##;
        assert!(show(src).contains(&r#""}":String"#.to_owned()));
    }
}
