# fstrs

[![crates.io](https://img.shields.io/crates/v/fstrs.svg)](https://crates.io/crates/fstrs) [![docs.rs](https://img.shields.io/docsrs/fstrs)](https://docs.rs/fstrs) [![CI](https://github.com/Mimikkk/fstrs/actions/workflows/ci.yml/badge.svg)](https://github.com/Mimikkk/fstrs/actions/workflows/ci.yml)

Rust's formatting macros, with expressions written between the string pieces:

```rust
use fstrs::println;

let grid = [[1, 2], [3, 4]];
let (i, j) = (1, 0);
println!("{i};{j}#" grid[i][j] " max=" grid.iter().flatten().max().unwrap():>3);
```

Expressions are real tokens, so rust-analyzer highlights, completes, navigates and renames them,
and compile errors point at the exact token. The macros only rearrange your tokens into a call to
the `std`/`core` macro: no runtime cost, no dependencies.

## Usage

```toml
[dependencies]
fstrs = "0.1"
```

Import macros by name to shadow the std ones (`use fstrs::*` is ambiguous with the prelude).
`f!` is short for `format!`.

```rust
use fstrs::{assert_eq, f};

let v = [3, 1, 2];
assert_eq!(f!("max=" v.iter().max().unwrap() " sum=" v.iter().sum::<i32>()), "max=3 sum=6");
assert_eq!(v.len(), 3, "got " v.len() " items: {v:?}");
```

Available: `f`, `format`, `print`, `println`, `eprint`, `eprintln`, `format_args`, `write`,
`writeln`, `panic`, `unreachable`, `todo`, `unimplemented`, `assert`, `assert_eq`, `assert_ne`
and their `debug_` variants. All but `f`, `format` and the print macros work in `no_std`.

## Syntax

- **String pieces** are std format strings: text, `{{`/`}}`, and `{name}` captures with specs.
  They take no positional arguments, so `{}` is an error.
- **Expressions** can be followed by a spec: `x:>5`, `v:?`, `n:#06b`, `x:>width$.prec$`.
  Put a piece between two expressions: `f!(a " " b)`.
- A single format string with arguments (`println!("{} {x}", a)`) goes to std unchanged.

```rust
use fstrs::f;

let (x, width, s) = (2.5, 8, "a");
assert_eq!(f!("[" x * 2.0:>width$.2 "]"), "[    5.00]");
assert_eq!(f!("eq=" s == "a" " len=" "abc".len()), "eq=true len=3");
```

A string literal starts a new piece unless it follows an operator (`s == "a"`) or has a method
called on it (`"abc".len()`). Wrap tuples and other top-level commas in parentheses:
`(a, b):?`.

## Expansion

```rust,ignore
println!("{a}+" b " = " a + b:>4);
// becomes
::std::println!("{__fstrs_0}{__fstrs_1} = {__fstrs_2:>4}",
    __fstrs_0 = ::core::format_args!("{a}+"), __fstrs_1 = b, __fstrs_2 = a + b);
```

Plain pieces are inlined. A piece with placeholders gets its own `format_args!`, so std checks
it and its captures rename correctly. Each expression is evaluated once, in order.

## License

[MIT](LICENSE)
