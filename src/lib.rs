#![doc = include_str!("../README.md")]

mod parse;

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

macro_rules! forward {
    ($($name:ident => $krate:ident::$target:ident $(after $prefix:literal)?;)*) => {$(
        #[doc = concat!(
            "[`", stringify!($krate), "::", stringify!($target), "!`](::", stringify!($krate), "::",
            stringify!($target), ") that also accepts expressions between string pieces. ",
            "See the [crate docs](crate)."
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

/// Prefix for the generated named arguments.
const PREFIX: &str = "__fstrs_";

type Error = (String, Span);

/// Forwards to `::krate::target!`. `prefix_args` is the number of arguments before the format
/// string (`write!(dst, ...)` has 1).
///
/// After those come either a normal std format string with its arguments (forwarded unchanged),
/// or a sequence of string pieces and expressions, which is turned into a format string with
/// named arguments.
fn expand(input: TokenStream, krate: &str, target: &str, prefix_args: usize) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    let Some(at) = format_position(&tokens, prefix_args) else {
        return invoke(krate, target, tokens);
    };
    let (head, rest) = tokens.split_at(at);
    if is_std_call(rest) {
        return invoke(krate, target, tokens);
    }
    match interpolate(rest) {
        Ok(args) => invoke(krate, target, head.iter().cloned().chain(args).collect()),
        Err((message, span)) => compile_error(&message, span),
    }
}

/// Index of the token after the `prefix_args`-th top-level comma (`0` when there are none).
fn format_position(tokens: &[TokenTree], prefix_args: usize) -> Option<usize> {
    if prefix_args == 0 {
        return Some(0);
    }
    let outside_generics = outside_generics(tokens);
    let mut commas = 0;
    for (index, token) in tokens.iter().enumerate() {
        if outside_generics[index] && is_punct(token, ',') {
            commas += 1;
            if commas == prefix_args {
                return Some(index + 1);
            }
        }
    }
    None
}

/// Nothing, or a string literal followed by nothing or a comma: a plain std call.
fn is_std_call(rest: &[TokenTree]) -> bool {
    match rest {
        [] => true,
        [first, after @ ..] => {
            string_literal(first).is_some() && after.first().is_none_or(|t| is_punct(t, ','))
        }
    }
}

/// Builds `"format", name = value, ...` from string pieces and expressions.
fn interpolate(rest: &[TokenTree]) -> Result<Vec<TokenTree>, Error> {
    let mut out = Output::default();
    let mut expr: Vec<TokenTree> = Vec::new();
    for (index, token) in rest.iter().enumerate() {
        let piece = string_literal(token).filter(|_| starts_piece(&expr, rest.get(index + 1)));
        match piece {
            Some(literal) => {
                out.expression(std::mem::take(&mut expr))?;
                out.piece(&literal, token);
            }
            None => expr.push(token.clone()),
        }
    }
    out.expression(expr)?;
    Ok(out.finish())
}

/// Whether a string literal at this point starts a new piece rather than being part of the
/// current expression (as in `x == "a"` or `"abc".len()`).
fn starts_piece(expr: &[TokenTree], next: Option<&TokenTree>) -> bool {
    if expr.is_empty() {
        return !next.is_some_and(|t| is_punct(t, '.'));
    }
    match expr.last() {
        // After an operator the literal is its operand, unless the operator ends a format spec
        // (`x:+ "..."`) or is the postfix `?`.
        Some(TokenTree::Punct(p)) if p.as_char() != '?' => split_spec(expr).is_some(),
        _ => true,
    }
}

/// The format string and named arguments being built.
#[derive(Default)]
struct Output {
    format: String,
    args: Vec<(String, TokenTree)>,
}

impl Output {
    fn next_name(&self) -> String {
        std::format!("{PREFIX}{}", self.args.len())
    }

    /// Plain pieces are copied into the format string. Pieces with placeholders are formatted
    /// by their own `format_args!`, so std checks them and their `{name}` captures resolve
    /// (and are renamed) where the user wrote them.
    fn piece(&mut self, value: &str, token: &TokenTree) {
        if parse::is_plain(value) {
            self.format.push_str(value);
            return;
        }
        let name = self.next_name();
        self.format.push_str(&std::format!("{{{name}}}"));
        let span = Span::call_site();
        let nested = [
            path(&["core", "format_args"], span),
            vec![
                punct('!', span),
                group(Delimiter::Parenthesis, [token.clone()]),
            ],
        ]
        .concat();
        self.args.push((name, group(Delimiter::None, nested)));
    }

    /// Adds `{__fstrs_N:spec}` for an expression, optionally followed by `:spec`.
    fn expression(&mut self, tokens: Vec<TokenTree>) -> Result<(), Error> {
        if tokens.is_empty() {
            return Ok(());
        }
        let outside_generics = outside_generics(&tokens);
        if let Some(comma) = tokens
            .iter()
            .zip(&outside_generics)
            .find(|(t, outside)| **outside && is_punct(t, ','))
        {
            return Err((
                "fstrs: unexpected `,`. Expressions are separated by string pieces; wrap a tuple in parentheses".into(),
                comma.0.span(),
            ));
        }
        let (value, spec) = match split_spec(&tokens) {
            Some(colon) => (&tokens[..colon], Some(&tokens[colon + 1..])),
            None => (&tokens[..], None),
        };
        let name = self.next_name();
        self.args
            .push((name.clone(), group(Delimiter::None, value.iter().cloned())));
        let spec = match spec {
            Some(spec) => std::format!(":{}", self.spec(spec)?),
            None => String::new(),
        };
        self.format.push_str(&std::format!("{{{name}{spec}}}"));
        Ok(())
    }

    /// Renders spec tokens as text. `name$` widths/precisions become named arguments holding
    /// the user's own identifier, so they resolve and rename like any other variable use.
    fn spec(&mut self, tokens: &[TokenTree]) -> Result<String, Error> {
        let mut text = String::new();
        for (index, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Ident(_) if tokens.get(index + 1).is_some_and(|t| is_punct(t, '$')) => {
                    let name = self.next_name();
                    text.push_str(&name);
                    self.args.push((name, token.clone()));
                }
                _ => text.push_str(&token.to_string()),
            }
        }
        if parse::is_valid_spec(&text) {
            Ok(text)
        } else {
            let shown: String = tokens.iter().map(ToString::to_string).collect();
            Err((
                std::format!("fstrs: invalid format spec `{shown}`"),
                tokens[0].span(),
            ))
        }
    }

    fn finish(self) -> Vec<TokenTree> {
        let span = Span::call_site();
        let mut out = vec![TokenTree::Literal(Literal::string(&self.format))];
        for (name, value) in self.args {
            out.extend([
                punct(',', span),
                Ident::new(&name, span).into(),
                punct('=', span),
                value,
            ]);
        }
        out
    }
}

/// Index of the `:` that starts a format spec, if any: the first top-level single colon after
/// a non-empty expression, followed only by plain tokens (a closure's `|x: u8|` or a label's
/// `'a: {` have `|` or a block after the colon).
fn split_spec(tokens: &[TokenTree]) -> Option<usize> {
    let outside_generics = outside_generics(tokens);
    // In `::`, the first colon is joint and followed by another colon.
    let path_start = |i: usize| {
        matches!(&tokens[i], TokenTree::Punct(p) if p.spacing() == Spacing::Joint)
            && tokens.get(i + 1).is_some_and(|t| is_punct(t, ':'))
    };
    let colon = (1..tokens.len()).find(|&i| {
        outside_generics[i]
            && is_punct(&tokens[i], ':')
            && !path_start(i)
            && !(is_punct(&tokens[i - 1], ':') && path_start(i - 1))
    })?;
    let plain = tokens[colon + 1..]
        .iter()
        .all(|t| !matches!(t, TokenTree::Group(_)) && !is_punct(t, '|'));
    plain.then_some(colon)
}

/// For each token, whether it is outside generic arguments (`f::<A, B>`, `<T as Trait>::f`),
/// whose commas and colons don't separate anything.
fn outside_generics(tokens: &[TokenTree]) -> Vec<bool> {
    let mut depth = 0usize;
    let mut outside = Vec::with_capacity(tokens.len());
    for (index, token) in tokens.iter().enumerate() {
        let prev = index.checked_sub(1).map(|i| &tokens[i]);
        if is_punct(token, '<') {
            // `::<` turbofish, or `<` starting a qualified path at the start of an argument.
            let opens = depth > 0
                || prev.is_some_and(|p| is_punct(p, ':'))
                || prev.is_none_or(|p| is_punct(p, ','));
            if opens {
                depth += 1;
            }
        }
        outside.push(depth == 0);
        // `>` closes, except as part of `->`.
        let arrow = prev.is_some_and(|p| matches!(p, TokenTree::Punct(p) if p.as_char() == '-' && p.spacing() == Spacing::Joint));
        if depth > 0 && is_punct(token, '>') && !arrow {
            depth -= 1;
        }
    }
    outside
}

/// The decoded value of a plain or raw string literal, also when passed through a
/// `macro_rules!` fragment (an invisible group).
fn string_literal(token: &TokenTree) -> Option<String> {
    match token {
        TokenTree::Literal(literal) => parse::unescape(&literal.to_string()),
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

fn is_punct(token: &TokenTree, ch: char) -> bool {
    matches!(token, TokenTree::Punct(p) if p.as_char() == ch)
}

fn punct(ch: char, span: Span) -> TokenTree {
    let mut punct = Punct::new(ch, Spacing::Alone);
    punct.set_span(span);
    punct.into()
}

fn group(delimiter: Delimiter, tokens: impl IntoIterator<Item = TokenTree>) -> TokenTree {
    Group::new(delimiter, tokens.into_iter().collect()).into()
}

/// `::a::b`
fn path(segments: &[&str], span: Span) -> Vec<TokenTree> {
    let mut out = Vec::with_capacity(segments.len() * 3);
    for segment in segments {
        let mut joint = Punct::new(':', Spacing::Joint);
        joint.set_span(span);
        out.extend([
            joint.into(),
            punct(':', span),
            Ident::new(segment, span).into(),
        ]);
    }
    out
}

/// `::krate::target!(args)`
fn invoke(krate: &str, target: &str, args: Vec<TokenTree>) -> TokenStream {
    let span = Span::call_site();
    let mut out = path(&[krate, target], span);
    out.extend([punct('!', span), group(Delimiter::Parenthesis, args)]);
    out.into_iter().collect()
}

fn compile_error(message: &str, span: Span) -> TokenStream {
    let mut message = Literal::string(message);
    message.set_span(span);
    let mut args = Group::new(Delimiter::Parenthesis, TokenTree::from(message).into());
    args.set_span(span);
    let mut out = path(&["core", "compile_error"], span);
    out.extend([punct('!', span), args.into()]);
    out.into_iter().collect()
}
