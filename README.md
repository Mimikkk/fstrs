# fstrs

Rust's formatting macros only accept plain names inside braces (`{x}`). `fstrs` provides
drop-in replacements where you write **any expression between string pieces**:

```rust
use fstrs::println;

let grid = [[1, 2], [3, 4]];
let (i, j, offset) = (1, 0, 7);
println!("{i};{j}-{i}{j}#" grid[i][j] "-{i}{j}#" grid[i][j] ", {offset}");
println!("max=" grid.iter().flatten().max().unwrap():>5 " rows=" grid.len());
```

- **Full editor support.** Expressions are real Rust tokens, so rust-analyzer highlights them,
  completes them, and goes to definition. Renaming a variable updates every use, including
  `{name}` captures inside the string pieces.
- **Errors point at the right spot.** A typo in an expression is underlined on the exact token
  (with rustc's "did you mean" suggestions). A mistake in a string piece is reported by std on
  that piece.
- **Zero runtime cost, zero dependencies.** The macro arranges your tokens into a call to the
  real `std`/`core` macro. It uses only `proc_macro` (no `syn`, no `quote`), so it compiles fast.
- **Drop-in.** A single format string with arguments, like `println!("{} {x:?}", a)`, is
  passed to std untouched.

## Usage

```toml
[dependencies]
fstrs = "0.1"
```

Import the macros you use by name; they shadow the `std` ones. (`use fstrs::*;` does not work:
Rust reports glob imports that clash with prelude macros as ambiguous.)

```rust
use fstrs::{assert_eq, format};

let v = vec![3, 1, 2];
let s = format!("max=" v.iter().max().unwrap() " sum=" v.iter().sum::<i32>());
assert_eq!(s, "max=3 sum=6");
assert_eq!(v.len(), 3, "expected 3 items, got " v.len() ": {v:?}");
```

`f!` is a short alias for `format!`:

```rust
use fstrs::f;

let name = "World";
assert_eq!(f!("Hello, " name.to_uppercase() "!"), "Hello, WORLD!");
```

| Macro | Forwards to |
|---|---|
| `f!`, `format!`, `print!`, `println!`, `eprint!`, `eprintln!` | `std` |
| `format_args!`, `write!`, `writeln!`, `panic!`, `unreachable!`, `todo!`, `unimplemented!` | `core` |
| `assert!`, `assert_eq!`, `assert_ne!`, `debug_assert!`, `debug_assert_eq!`, `debug_assert_ne!` | `core` |

Only `f!`, `format!` and the print macros need `std`. The rest work in `#![no_std]`.

## Syntax

The arguments are string pieces and expressions, in any order:

- A **string piece** is a normal std format string: text, `{{`/`}}` escapes and `{name}`
  captures with any spec (`{name:>5}`). Pieces have no positional arguments, so `{}` is an
  error, just like `std::println!("{}")`.
- An **expression** is any Rust expression. It can be followed by a format spec after a
  colon: `x:>5`, `v:?`, `n:#06b`, `price:.2`. Widths and precisions can name variables:
  `x:>width$.prec$`.
- Put a string piece between two expressions: `f!(a " " b)`.

```rust
use fstrs::f;
use std::collections::HashMap;

let (x, width, prec) = (3.14159, 8, 2);
assert_eq!(f!("[" x * 2.0:>width$.prec$ "]"), "[    6.28]");

let m = HashMap::from([("k", 1)]);
let s = "a";
assert_eq!(f!("get=" m["k"] " eq=" s == "a"), "get=1 eq=true");
assert_eq!(f!("unique=" [1, 2, 2].iter().collect::<std::collections::HashSet<_>>().len()), "unique=2");
```

## How it works

```rust,ignore
println!("{a}+" b ":" a + b:>4);
// expands to
::std::println!(
    "{__fstrs_0}{__fstrs_1}:{__fstrs_2:>4}",
    __fstrs_0 = ::core::format_args!("{a}+"),
    __fstrs_1 = b,
    __fstrs_2 = a + b,
);
```

- Pieces without placeholders are copied into the format string.
- A piece with placeholders gets its own `format_args!`. std checks it on its own, so errors
  and `{name}` captures stay attached to the piece you wrote (this is what makes rename work
  inside pieces). Formatting it costs one extra indirect call, with no allocation.
- Each expression becomes a named argument, evaluated once, in order.

## Rules

- A string literal starts a new piece, except right after an operator (`x == "a"`) or when a
  method is called on it (`"abc".len()`). Wrap anything else in parentheses: `("a", 1):?`.
- A top-level comma is an error. Wrap a tuple in parentheses: `(a, b):?`.
- A colon starts a format spec unless it is part of a path (`a::b`) or a closure's parameter
  type. An invalid spec is reported as `invalid format spec`.
- For the `write!`/`assert*!` families, the pieces start after the 1st (or 2nd for
  `*_eq`/`*_ne`) top-level comma. Commas inside generics (`f::<A, B>()`) are skipped.

```rust,compile_fail
use fstrs::println;
let (a, b) = (1, 2);
println!("pair " a, b); // error: wrap a tuple in parentheses
```

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
