#![doc = include_str!("../README.md")]
#![cfg_attr(feature = "nightly", feature(proc_macro_span))]

mod parse;

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

macro_rules! forward {
    ($($name:ident => $krate:ident::$target:ident $(after $prefix:literal)?;)*) => {$(
        #[doc = concat!(
            "[`", stringify!($krate), "::", stringify!($target), "!`](::", stringify!($krate), "::",
            stringify!($target), ") that also accepts expressions inside `{}`. See the [crate docs](crate)."
        )]
        #[proc_macro]
        pub fn $name(input: TokenStream) -> TokenStream {
            expand(input, stringify!($krate), stringify!($target), 0 $(+ $prefix)?)
        }
    )*};
}

forward! {
    f => std::format;
    format => std::format;
    print => std::print;
    println => std::println;
    eprint => std::eprint;
    eprintln => std::eprintln;
    format_args => core::format_args;
    write => core::write after 1;
    writeln => core::writeln after 1;
    panic => core::panic;
    unreachable => core::unreachable;
    todo => core::todo;
    unimplemented => core::unimplemented;
    assert => core::assert after 1;
    debug_assert => core::debug_assert after 1;
    assert_eq => core::assert_eq after 2;
    assert_ne => core::assert_ne after 2;
    debug_assert_eq => core::debug_assert_eq after 2;
    debug_assert_ne => core::debug_assert_ne after 2;
}

/// Rewrites the format string and forwards everything to `::krate::target!`.
/// `prefix_args` is the number of arguments before the format string (`write!(dst, ...)` has 1).
fn expand(input: TokenStream, krate: &str, target: &str, prefix_args: usize) -> TokenStream {
    let mut args: Vec<TokenTree> = input.into_iter().collect();
    let Some(at) = format_string_position(&args, prefix_args) else {
        return invoke(krate, target, args);
    };
    let Some(lit) = string_literal(&args[at]) else {
        return invoke(krate, target, args);
    };
    let span = lit.span();
    // Not a plain string literal, or nothing to rewrite: let std handle it unchanged.
    let Some(decoded) = parse::unescape(&lit.to_string()) else {
        return invoke(krate, target, args);
    };
    let rewrite = match parse::rewrite(&decoded.value) {
        Ok(Some(rewrite)) => rewrite,
        Ok(None) => return invoke(krate, target, args),
        Err(message) => return compile_error(&message, span),
    };
    let spans = Spans {
        lit: &lit,
        offsets: &decoded.offsets,
        whole: span,
    };

    let mut format = Literal::string(&rewrite.format);
    format.set_span(span);
    args[at] = format.into();
    if !matches!(args.last(), Some(TokenTree::Punct(p)) if p.as_char() == ',') {
        args.push(punct(',', span));
    }
    for (index, expr) in rewrite.exprs.iter().enumerate() {
        let Ok(tokens) = expr.text.parse::<TokenStream>() else {
            let message = std::format!("cannot tokenize expression `{}`", expr.text);
            return compile_error(&message, span);
        };
        args.push(Ident::new(&std::format!("{}{index}", parse::PREFIX), span).into());
        args.push(punct('=', span));
        args.push(Group::new(Delimiter::None, spans.place(tokens, expr)).into());
        args.push(punct(',', span));
    }
    invoke(krate, target, args)
}

/// Assigns spans to expression tokens.
///
/// By default every token gets the whole format string's span: names resolve where the user
/// wrote them, and errors underline the string. With the `nightly` feature each token gets
/// its exact position inside the string (`Literal::subspan`), so errors point at the token.
struct Spans<'a> {
    #[cfg_attr(not(feature = "nightly"), allow(dead_code))]
    lit: &'a Literal,
    #[cfg_attr(not(feature = "nightly"), allow(dead_code))]
    offsets: &'a [usize],
    whole: Span,
}

impl Spans<'_> {
    #[cfg(not(feature = "nightly"))]
    fn place(&self, tokens: TokenStream, _: &parse::Expr) -> TokenStream {
        respan(tokens, self.whole)
    }

    #[cfg(feature = "nightly")]
    fn place(&self, tokens: TokenStream, expr: &parse::Expr) -> TokenStream {
        let mut cursor = Cursor {
            text: &expr.text,
            pos: 0,
            lost: false,
        };
        self.place_in(tokens, expr.start, &mut cursor)
    }

    /// Walks the tokens in source order, finding each one in the expression text.
    /// If the text stops matching (e.g. a comment), the remaining tokens get the whole span.
    #[cfg(feature = "nightly")]
    fn place_in(&self, tokens: TokenStream, base: usize, cursor: &mut Cursor) -> TokenStream {
        let range = |found: Option<(usize, usize)>| match found {
            Some((start, end)) => self.range(base + start, base + end),
            None => self.whole,
        };
        tokens
            .into_iter()
            .map(|mut token| {
                if let TokenTree::Group(group) = &token {
                    let (open, close) = match group.delimiter() {
                        Delimiter::Parenthesis => ("(", ")"),
                        Delimiter::Brace => ("{", "}"),
                        Delimiter::Bracket => ("[", "]"),
                        Delimiter::None => ("", ""),
                    };
                    let open = cursor.take(open);
                    let inner = self.place_in(group.stream(), base, cursor);
                    let close = cursor.take(close);
                    let mut placed = Group::new(group.delimiter(), inner);
                    placed.set_span(range(
                        open.zip(close).map(|((start, _), (_, end))| (start, end)),
                    ));
                    return placed.into();
                }
                token.set_span(range(cursor.take(&token.to_string())));
                token
            })
            .collect()
    }

    /// Span of bytes `start..end` of the decoded format string.
    #[cfg(feature = "nightly")]
    fn range(&self, start: usize, end: usize) -> Span {
        self.lit
            .subspan(self.offsets[start]..self.offsets[end])
            .unwrap_or(self.whole)
    }
}

#[cfg(feature = "nightly")]
struct Cursor<'a> {
    text: &'a str,
    pos: usize,
    lost: bool,
}

#[cfg(feature = "nightly")]
impl Cursor<'_> {
    /// Skips whitespace, then consumes `expected`. Returns its byte range in the text.
    fn take(&mut self, expected: &str) -> Option<(usize, usize)> {
        if self.lost || expected.is_empty() {
            return None;
        }
        let rest = &self.text[self.pos..];
        let start = self.pos + rest.len() - rest.trim_start().len();
        if !self.text[start..].starts_with(expected) {
            self.lost = true;
            return None;
        }
        self.pos = start + expected.len();
        Some((start, self.pos))
    }
}

/// Index of the format string: first token, or the token after the `prefix_args`-th top-level comma.
fn format_string_position(args: &[TokenTree], prefix_args: usize) -> Option<usize> {
    if prefix_args == 0 {
        return (!args.is_empty()).then_some(0);
    }
    let mut commas = 0;
    for (index, token) in args.iter().enumerate() {
        if matches!(token, TokenTree::Punct(p) if p.as_char() == ',') {
            commas += 1;
            if commas == prefix_args {
                return (index + 1 < args.len()).then_some(index + 1);
            }
        }
    }
    None
}

/// The literal itself, or one passed through a `macro_rules!` fragment (an invisible group).
fn string_literal(token: &TokenTree) -> Option<Literal> {
    match token {
        TokenTree::Literal(lit) => Some(lit.clone()),
        TokenTree::Group(group) if group.delimiter() == Delimiter::None => {
            let mut inner = group.stream().into_iter();
            match (inner.next(), inner.next()) {
                (Some(token), None) => string_literal(&token),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Gives every token the format string's span, so names resolve where the user wrote them
/// and errors point at the format string.
fn respan(tokens: TokenStream, span: Span) -> TokenStream {
    tokens
        .into_iter()
        .map(|mut token| {
            if let TokenTree::Group(group) = &token {
                token = Group::new(group.delimiter(), respan(group.stream(), span)).into();
            }
            token.set_span(span);
            token
        })
        .collect()
}

fn punct(ch: char, span: Span) -> TokenTree {
    let mut punct = Punct::new(ch, Spacing::Alone);
    punct.set_span(span);
    punct.into()
}

/// `::krate::target!(args)`
fn invoke(krate: &str, target: &str, args: Vec<TokenTree>) -> TokenStream {
    let span = Span::call_site();
    let path_sep = || -> [TokenTree; 2] {
        let mut first = Punct::new(':', Spacing::Joint);
        first.set_span(span);
        [first.into(), punct(':', span)]
    };
    let mut out = Vec::with_capacity(8);
    out.extend(path_sep());
    out.push(Ident::new(krate, span).into());
    out.extend(path_sep());
    out.push(Ident::new(target, span).into());
    out.push(punct('!', span));
    out.push(Group::new(Delimiter::Parenthesis, args.into_iter().collect()).into());
    out.into_iter().collect()
}

fn compile_error(message: &str, span: Span) -> TokenStream {
    let mut message = Literal::string(&std::format!("fstrs: {message}"));
    message.set_span(span);
    let tokens = invoke("core", "compile_error", vec![message.into()]);
    respan(tokens, span)
}
