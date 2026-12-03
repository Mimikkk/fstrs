//! Starts `fstrs-ls` (from the fstrs repository) for Rust files.

use zed_extension_api::{self as zed, LanguageServerId, Result, Worktree};

struct Fstrs;

impl zed::Extension for Fstrs {
    fn new() -> Self {
        Fstrs
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        let command = worktree.which("fstrs-ls").ok_or_else(|| {
            "fstrs-ls not found on PATH. Install it from the fstrs repository with \
             `cargo install --path editors/fstrs-ls`."
                .to_owned()
        })?;
        Ok(zed::Command {
            command,
            args: Vec::new(),
            env: worktree.shell_env(),
        })
    }
}

zed::register_extension!(Fstrs);
