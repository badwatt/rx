use std::io::Write;

use crate::domain::error::Error;
use crate::terminal::ansi::{self, Palette};

/// Project version, embedded from `[package].version` in `Cargo.toml` — the
/// single source of truth.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Version string.
fn version() -> &'static str {
    VERSION
}

/// Print the help banner.
pub(crate) fn print_help(writer: &mut dyn Write) -> Result<(), Error> {
    ansi::write_flush(
        writer,
        "\n*****************************************************\n RX - A simple CLI tool to update your NixOS system\n*****************************************************\n-r, --repo        : set repo path (default is $HOME/.dotfiles)\n-n, --hostname    : set hostname (default is OS hostname)\n-k, --keep        : set generations to keep (default is 10)\n-j, --jobs        : cap Nix max-jobs for the rebuild\n-c, --cores       : cap Nix cores for the rebuild\n-u, --update      : set update to true (default is false)\n    --update-command : replace `nix flake update` (run at the repo root)\n-d, --diff        : set diff to true, or --diff=full to show every package
                    (default is false)\n-y, --yes         : assume yes for all prompts (default is false)
    --install-bootloader : install the bootloader during activation
    --no-systemd-run : activate without a transient systemd unit
    --continue-on-activation-failure : add the generation even if activation
                    fails
    --keep-since  : also delete generations older than <days>d
    --keep-going  : keep building after a failed derivation
    --fallback    : build locally when substituters fail
    --repair      : verify and repair store paths while building
    --accept-flake-config : trust the flake's nixConfig
    --builders    : extra build machines, e.g. ssh://host x86_64-linux
    --specialisation : activate this specialisation of the built system
    --no-specialisation : ignore the specialisation the system booted
    --            : pass the rest to `nix build` verbatim
    --rollback    : switch back to the previous generation (skips the pipeline)
    --rollback-to : switch back to a specific generation number\n    --only        : run only these steps (pull,flake,stage,rebuild,cleanup,diff)\n    --dry-run     : print commands without executing them\n    --rom         : render rebuild logs with embedded ROM (true/false,\n                    default: true)\n    --color       : force color on/off (true/false, default: $COLOR or TTY)\n    --completions : print shell completions (bash,zsh,fish)\n-h, --help        : Display this help message\n-v, --version     : Display the current version\n\n",
    )?;
    Ok(())
}

/// Print the version line.
pub(crate) fn print_version(writer: &mut dyn Write, palette: Palette) -> Result<(), Error> {
    ansi::write_flush(
        writer,
        &format!(
            "{}RX version: {}{}\n",
            palette.yellow,
            version(),
            palette.reset
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_help_contains_rx() {
        let mut buf = Vec::new();
        assert!(print_help(&mut buf).is_ok());
        assert!(String::from_utf8_lossy(&buf).contains("RX"));
    }

    #[test]
    fn print_version_prints_the_package_version() {
        let mut buf = Vec::new();
        assert!(print_version(&mut buf, Palette::PLAIN).is_ok());
        assert_eq!(
            String::from_utf8_lossy(&buf),
            format!("RX version: {}\n", version())
        );
    }

    #[test]
    fn print_help_error_propagation() {
        let mut writer = crate::test_support::FailingWriter;
        assert!(print_help(&mut writer).is_err());
    }

    #[test]
    fn print_version_error_propagation() {
        let mut writer = crate::test_support::FailingWriter;
        assert!(print_version(&mut writer, Palette::COLOR).is_err());
    }
}
