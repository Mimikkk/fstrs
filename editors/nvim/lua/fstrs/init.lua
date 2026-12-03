-- Highlights Rust expressions inside fstrs format strings by running `fstrs-ls` next to
-- rust-analyzer. Requires Neovim 0.11+ (vim.lsp.config / vim.lsp.enable).
--
--   require("fstrs").setup()
--
-- Options:
--   cmd                    command that starts the server (default: { "fstrs-ls" })
--   configure_rust_analyzer  turn off rust-analyzer's string tokens so they don't paint over
--                            the expressions (default: true)

local M = {}

-- fstrs-ls uses rust-analyzer's token names. Neovim links the standard ones by default;
-- these are the rest. `default = true` keeps any colours your colorscheme already sets.
local links = {
  formatSpecifier = "@string.special",
  selfKeyword = "@variable.builtin",
  boolean = "@boolean",
  character = "@character",
  lifetime = "@label",
  parenthesis = "@punctuation.bracket",
  bracket = "@punctuation.bracket",
  brace = "@punctuation.bracket",
  dot = "@punctuation.delimiter",
  colon = "@punctuation.delimiter",
  comma = "@punctuation.delimiter",
  punctuation = "@punctuation.delimiter",
}

function M.setup(opts)
  opts = opts or {}
  local cmd = opts.cmd or { "fstrs-ls" }
  if vim.fn.executable(cmd[1]) == 0 then
    vim.notify(
      "fstrs: `" .. cmd[1] .. "` not found. Install it with `cargo install --path editors/fstrs-ls` from the fstrs repository.",
      vim.log.levels.WARN
    )
    return
  end

  for token, group in pairs(links) do
    vim.api.nvim_set_hl(0, "@lsp.type." .. token .. ".rust", { link = group, default = true })
  end

  vim.lsp.config("fstrs_ls", {
    cmd = cmd,
    filetypes = { "rust" },
    root_markers = { "Cargo.toml", ".git" },
  })
  vim.lsp.enable("fstrs_ls")

  if opts.configure_rust_analyzer ~= false then
    -- Merged into your existing rust_analyzer config.
    vim.lsp.config("rust_analyzer", {
      settings = { ["rust-analyzer"] = { semanticHighlighting = { strings = { enable = false } } } },
    })
  end
end

return M
