# Editor support for fstrs

rust-analyzer only highlights plain names inside format strings (`{total}`). In
`{v.iter().max().unwrap():>5}` it stops after `v` and shows the rest as string text. The
editor integrations here highlight the whole expression.

| Editor | How | Directory |
|---|---|---|
| VS Code, Cursor | TextMate injection grammar (no binary needed) | `vscode/` |
| Zed | Extension that starts `fstrs-ls` | `zed/` |
| Neovim 0.11+ | Lua module that starts `fstrs-ls` | `nvim/` |

`fstrs-ls` (`fstrs-ls/`) is a small language server that only provides semantic tokens for
expressions inside fstrs format strings. It reuses the macro's own placeholder parser
(`src/parse.rs`), so the editor and the compiler always agree on where an expression starts and
ends. It runs alongside rust-analyzer and doesn't replace it.

All of them colour expressions **lexically**: method calls, paths, types, literals and
operators get distinct colours, but there is no type information, hover or go-to-definition
inside the braces.

A call counts as fstrs when it's written `fstrs::name!(...)`, or as a bare `name!(...)` in a
file that contains `use fstrs`. (The VS Code grammar can't see imports, so it highlights every
`println!`, `format!`, `write!`, … call. That's harmless for std calls.)

## Install `fstrs-ls` (Zed, Neovim)

```sh
cargo install --path editors/fstrs-ls
```

This puts `fstrs-ls` in `~/.cargo/bin`, which must be on your `PATH`.

## VS Code / Cursor

Build and install the extension:

```sh
cd editors/vscode
npx @vscode/vsce package          # creates fstrs-0.1.0.vsix
code --install-extension fstrs-0.1.0.vsix     # or: cursor --install-extension ...
```

The extension turns off `rust-analyzer.semanticHighlighting.strings.enable` by default.
rust-analyzer's string colouring would otherwise paint over the grammar. Strings stay coloured
by the grammar. If you set that option to `true` yourself, the expressions go back to string
colour.

## Zed

1. Install `fstrs-ls` (above).
2. Command palette → `zed: install dev extension` → select `editors/zed`. Zed compiles the
   extension to WebAssembly itself; it needs Rust installed through rustup.
3. Turn on semantic tokens for Rust and put `fstrs-ls` after rust-analyzer in your
   `settings.json`:

```jsonc
{
  "languages": {
    "Rust": {
      "semantic_tokens": "combined",
      "language_servers": ["rust-analyzer", "fstrs-ls", "..."]
    }
  },
  "lsp": {
    "rust-analyzer": {
      "initialization_options": {
        "semanticHighlighting": { "strings": { "enable": false } }
      }
    }
  }
}
```

- `semantic_tokens: "combined"` is required. Zed's default (`"off"`) ignores tokens from all
  language servers, and an extension can't add highlighting rules to Zed's built-in Rust
  support ([zed#65382](https://github.com/zed-industries/zed/issues/65382)). This also turns on
  rust-analyzer's own semantic highlighting for the rest of your Rust code.
- Zed ranks overlapping tokens by the order in `language_servers`, later wins. Disabling
  rust-analyzer's string tokens also keeps them from covering the expressions.
- If the extension can't find `fstrs-ls`, Zed's log (`zed: open log`) says so.

## Neovim (0.11+)

Add `editors/nvim` to your runtime path, then call `setup`. With lazy.nvim:

```lua
{
  dir = "/path/to/fstrs/editors/nvim",
  ft = "rust",
  config = function() require("fstrs").setup() end,
}
```

`setup` registers and enables `fstrs_ls` through `vim.lsp.config`/`vim.lsp.enable`. It links
fstrs-ls's extra token types (`formatSpecifier`, `parenthesis`, …) to standard highlight groups
unless your colorscheme already defines them. It also disables rust-analyzer's string tokens by
merging into your `rust_analyzer` config. Pass `{ configure_rust_analyzer = false }` if you set
that up yourself (e.g. with rustaceanvim:
`settings = { ["rust-analyzer"] = { semanticHighlighting = { strings = { enable = false } } } }`).

## Development

- `fstrs-ls`: `cargo test` in `editors/fstrs-ls`.
- Check what a server sends: `python -I tools/lsp_tokens.py --server=<path to fstrs-ls> <crate dir> <file>`.
  Without `--server` it queries rust-analyzer.
- VS Code grammar: edit `vscode/syntaxes/generate.py`, then
  `python generate.py fstrs.injection.json`. To see the scopes it produces, run
  `node vscode/test/tokenize.mjs <node_modules with vscode-textmate and vscode-oniguruma> <VS Code's rust.tmLanguage.json> vscode/syntaxes/fstrs.injection.json vscode/test/sample.rs`.
- The macro list exists in three places: `forward!` in `src/lib.rs`, `MACROS` in
  `fstrs-ls/src/highlight.rs`, and `SIMPLE`/`PREFIXED` in `vscode/syntaxes/generate.py`.
  Update all of them together.
