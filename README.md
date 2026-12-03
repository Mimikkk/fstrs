# fstrs

Rust's formatting macros only accept plain names inside braces (`{x}`). `fstrs` provides
drop-in replacements that accept **any expression**:

```rust
use fstrs::println;

let grid = [[1, 2], [3, 4]];
let (i, j, offset) = (1, 0, 7);
println!("{i};{j}-{i}{j}#{grid[i][j]}-{i}{j}#{grid[i][j]}, {offset}");
println!("{grid[i][j] * 10:>5} {grid.len():?} {i + j:#06b}");
```

- **Zero runtime cost.** The macro only rewrites the format string and forwards to the real
  `std`/`core` macro, so the generated code is the same as writing the arguments yourself.
- **Zero dependencies.** It uses only `proc_macro` (no `syn`, no `quote`), so it compiles fast.
- **Drop-in.** Format specs, `{{`/`}}` escapes, positional `{}`/`{0}`, named `{name}`
  arguments and `width$` all behave exactly like in `std`.

## Usage

```toml
[dependencies]
fstrs = "0.1"
```

Import the macros you use by name; they shadow the `std` ones. (`use fstrs::*;` does not work:
Rust reports glob imports that clash with prelude macros as ambiguous.)

```rust
use fstrs::{format, println, assert_eq};

let v = vec![3, 1, 2];
let s = format!("max={v.iter().max().unwrap()} sum={v.iter().sum::<i32>()}");
assert_eq!(s, "max=3 sum=6");
assert_eq!(v.len(), 3, "expected 3 items, got {v.len()}: {v:?}");
```

`f!` is a short alias for `format!`:

```rust
use fstrs::f;

let name = "World";
assert_eq!(f!("Hello, {name.to_uppercase()}!"), "Hello, WORLD!");
```

| Macro | Forwards to |
|---|---|
| `f!`, `format!`, `print!`, `println!`, `eprint!`, `eprintln!` | `std` |
| `format_args!`, `write!`, `writeln!`, `panic!`, `unreachable!`, `todo!`, `unimplemented!` | `core` |
| `assert!`, `assert_eq!`, `assert_ne!`, `debug_assert!`, `debug_assert_eq!`, `debug_assert_ne!` | `core` |

Only `f!`, `format!` and the print macros need `std`. The rest work in `#![no_std]`.

## How it works

```rust,ignore
println!("{a}+{b}={a + b:>4}");
// expands to
::std::println!("{a}+{b}={__fstrs_0:>4}", __fstrs_0 = a + b,);
```

Placeholders that `std` already understands (`{}`, `{0}`, `{name}`) are left alone.
Every other placeholder becomes a named argument. The text up to the first top-level `:`
that is followed by a valid format spec is the expression, so `::`, struct literals,
closures, string and char literals inside expressions all work:

```rust
use fstrs::format;
# struct P { x: i32 }
# let m = std::collections::HashMap::from([("}", 1)]);
assert_eq!(format!("{i8::MAX}"), "127");
assert_eq!(format!("{300_u16 as u8:#x}"), "0x2c");
assert_eq!(format!(r#"{m["}"]}"#), "1");
assert_eq!(format!("{P { x: 1 }.x:03}"), "001");
```

## Rules

- Each placeholder evaluates its expression **once**, in order, after any explicit arguments.
  The same expression written twice is evaluated twice.
- A top-level comma is an error. Wrap it in parentheses to format a tuple: `{(a, b):?}`.
- `{{` is always an escaped brace, so a block expression needs a space: `{ {x} }`.
- Compile errors in an expression underline the whole format string, since a proc macro can't
  point inside a string literal on stable Rust. On nightly, enable the `nightly` feature to
  get errors on the exact token (`fstrs = { version = "0.1", features = ["nightly"] }`).
- For the `write!`/`assert*!` families, the format string is found after the 1st (or 2nd for
  `*_eq`/`*_ne`) top-level comma. A comma inside unparenthesized generics in those first
  arguments (`assert!(f::<A, B>(), "...")`) shifts this; it then falls back to plain `std`
  behaviour.

```rust,compile_fail
use fstrs::println;
let (a, b) = (1, 2);
println!("{a, b}"); // error: wrap it in parentheses
```

## Editor support

On its own, rust-analyzer highlights only the `{`, `}`, format specs and plain names like
`{total}` in fstrs strings. In `{v.iter().max()}` it stops after `v` and shows the rest as
string text, and a macro can't change that.

The repository's `editors/` directory has integrations that highlight the whole expression in
**VS Code / Cursor** (a grammar), **Zed** (an extension) and **Neovim** (a Lua module). Zed and
Neovim use `fstrs-ls`, a small language server in the same directory. See `editors/README.md`
for setup.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
