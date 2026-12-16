//! Shell completions, printed by `rx --completions <shell>`.
//!
//! The scripts are static so the binary stays dependency free: no completion
//! generator crate, no build step, and no runtime parsing beyond the shell name.

use std::fmt;
use std::io::Write;

use crate::domain::error::Error;
use crate::terminal::ansi;

/// Shell flavours we can emit completions for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    /// Every supported shell, for help and error messages.
    pub(crate) const ALL: [Shell; 3] = [Shell::Bash, Shell::Zsh, Shell::Fish];

    /// CLI name of the shell.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
            Shell::Fish => "fish",
        }
    }

    /// Look a shell up by its CLI name.
    pub(crate) fn from_name(name: &str) -> Option<Shell> {
        Shell::ALL.into_iter().find(|shell| shell.name() == name)
    }

    /// Comma-separated shell names, for error messages.
    pub(crate) fn names() -> String {
        Shell::ALL.map(Shell::name).join(",")
    }

    /// The completion script for this shell.
    pub(crate) fn script(self) -> &'static str {
        match self {
            Shell::Bash => BASH,
            Shell::Zsh => ZSH,
            Shell::Fish => FISH,
        }
    }
}

impl fmt::Display for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Write the completion script for `shell`.
pub(crate) fn print(writer: &mut dyn Write, shell: Shell) -> Result<(), Error> {
    ansi::write_flush(writer, shell.script())?;
    Ok(())
}

const BASH: &str = r#"# bash completion for rx
# Install: rx --completions bash | sudo tee /etc/bash_completion.d/rx
_rx() {
    local cur words
    cur="${COMP_WORDS[COMP_CWORD]}"
    words="--repo --hostname --keep --keep-since --jobs --cores --update \
--update-command --diff --yes --only --dry-run --rom --color --completions \
--install-bootloader --no-systemd-run --continue-on-activation-failure \
--rollback --rollback-to --keep-going --fallback --repair --accept-flake-config \
--builders --specialisation --no-specialisation \
--help --version \
-r -n -k -j -c -u -d -y -h -v"

    case "${COMP_WORDS[COMP_CWORD-1]}" in
        -r|--repo)
            COMPREPLY=( $(compgen -f -- "$cur") )
            return
            ;;
        --only)
            COMPREPLY=( $(compgen -W "pull flake stage rebuild cleanup diff" -- "$cur") )
            return
            ;;
        --completions)
            COMPREPLY=( $(compgen -W "bash zsh fish" -- "$cur") )
            return
            ;;
        --rom|--color)
            COMPREPLY=( $(compgen -W "true false" -- "$cur") )
            return
            ;;
    esac

    COMPREPLY=( $(compgen -W "$words" -- "$cur") )
}

complete -F _rx rx
"#;

const ZSH: &str = r#"#compdef rx
# zsh completion for rx
# Install: rx --completions zsh > "${fpath[1]}/_rx"
_rx() {
    _arguments -s \
        '(-r --repo)'{-r,--repo}'[path to the dotfiles repo]:repo:_files -/' \
        '(-n --hostname)'{-n,--hostname}'[hostname for the flake attribute]:hostname:' \
        '(-k --keep)'{-k,--keep}'[generations to keep]:count:' \
        '--keep-since[delete generations older than this]:days:' \
        '(-j --jobs)'{-j,--jobs}'[cap nix max-jobs]:count:' \
        '(-c --cores)'{-c,--cores}'[cap nix cores]:count:' \
        '(-u --update)'{-u,--update}'[update flake inputs first]' \
        '--update-command[replace nix flake update]:command:' \
        '(-d --diff)'{-d,--diff}'[show the closure diff]' \
        '--diff=[show the hidden packages too]:mode:(full)' \
        '(-y --yes)'{-y,--yes}'[assume yes for all prompts]' \
        '--only[run only these steps]:steps:(pull flake stage rebuild cleanup diff)' \
        '--dry-run[print commands without executing them]' \
        '--rom=[render rebuild logs with the embedded ROM monitor]:bool:(true false)' \
        '--color=[color output]:bool:(true false)' \
        '--completions[print shell completions]:shell:(bash zsh fish)' \
        '--install-bootloader[install the bootloader during activation]' \
        '--no-systemd-run[activate without a transient systemd unit]' \
        '--continue-on-activation-failure[add the generation even if activation fails]' \
        '--rollback[switch back to the previous generation]' \
        '--rollback-to[switch back to a specific generation]:generation:' \
        '--keep-going[keep building after a failed derivation]' \
        '--fallback[build locally when substituters fail]' \
        '--repair[verify and repair store paths]' \
        '--accept-flake-config[trust the flake nixConfig]' \
        '--builders[extra build machines]:spec:' \
        '--specialisation[activate this specialisation]:name:' \
        '--no-specialisation[ignore the booted specialisation]' \
        '(-h --help)'{-h,--help}'[print help]' \
        '(-v --version)'{-v,--version}'[print the version]'
}

_rx "$@"
"#;

const FISH: &str = r#"# fish completion for rx
# Install: rx --completions fish > ~/.config/fish/completions/rx.fish
complete -c rx -s r -l repo -d 'path to the dotfiles repo' -r -F
complete -c rx -s n -l hostname -d 'hostname for the flake attribute' -r
complete -c rx -s k -l keep -d 'generations to keep' -r
complete -c rx -l keep-since -d 'delete generations older than this' -r
complete -c rx -s j -l jobs -d 'cap nix max-jobs' -r
complete -c rx -s c -l cores -d 'cap nix cores' -r
complete -c rx -s u -l update -d 'update flake inputs first'
complete -c rx -l update-command -d 'replace nix flake update' -r
complete -c rx -s d -l diff -d 'show the closure diff'
complete -c rx -l diff -d 'show the hidden packages too' -r -f -a "full"
complete -c rx -s y -l yes -d 'assume yes for all prompts'
complete -c rx -l only -d 'run only these steps' -r -f -a "pull flake stage rebuild cleanup diff"
complete -c rx -l dry-run -d 'print commands without executing them'
complete -c rx -l rom -d 'render rebuild logs with the embedded ROM monitor' -r -f -a "true false"
complete -c rx -l color -d 'color output' -r -f -a "true false"
complete -c rx -l completions -d 'print shell completions' -r -f -a "bash zsh fish"
complete -c rx -l install-bootloader -d 'install the bootloader during activation'
complete -c rx -l no-systemd-run -d 'activate without a transient systemd unit'
complete -c rx -l continue-on-activation-failure -d 'add the generation even if activation fails'
complete -c rx -l rollback -d 'switch back to the previous generation'
complete -c rx -l rollback-to -d 'switch back to a specific generation' -r
complete -c rx -l keep-going -d 'keep building after a failed derivation'
complete -c rx -l fallback -d 'build locally when substituters fail'
complete -c rx -l repair -d 'verify and repair store paths'
complete -c rx -l accept-flake-config -d 'trust the flake nixConfig'
complete -c rx -l builders -d 'extra build machines' -r
complete -c rx -l specialisation -d 'activate this specialisation' -r
complete -c rx -l no-specialisation -d 'ignore the booted specialisation'
complete -c rx -s h -l help -d 'print help'
complete -c rx -s v -l version -d 'print the version'
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_names_round_trip() {
        for shell in Shell::ALL {
            assert_eq!(Shell::from_name(shell.name()), Some(shell));
            assert_eq!(shell.to_string(), shell.name());
        }
        assert!(Shell::from_name("powershell").is_none());
        assert_eq!(Shell::names(), "bash,zsh,fish");
    }

    /// Every long flag the parser accepts, read from its source so a new flag
    /// cannot silently miss the completion scripts.
    fn parser_long_flags() -> Vec<&'static str> {
        let mut flags = Vec::new();
        for token in include_str!("parse.rs").split('"') {
            // A flag is `--` plus lower-case words; this skips the `"--"` prefix
            // literal and the escaped occurrences inside error messages.
            let is_flag = token.len() > 2
                && token.starts_with("--")
                && token.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            if is_flag && !flags.contains(&token) {
                flags.push(token);
            }
        }
        flags
    }

    /// Fish spells long options `-l only`, the others `--only`.
    fn mentions_flag(script: &str, flag: &str) -> bool {
        script.contains(flag) || script.contains(&format!("-l {}", &flag[2..]))
    }

    #[test]
    fn every_script_completes_the_binary_every_flag_and_every_step() {
        let flags = parser_long_flags();
        assert_eq!(flags.len(), 29);
        for shell in Shell::ALL {
            let script = shell.script();
            assert!(script.contains("rx"));
            // Counted instead of asserted per item: the message of a failing
            // `assert!` is user code that coverage would never see run.
            let missing_flags = flags
                .iter()
                .filter(|flag| !mentions_flag(script, flag))
                .count();
            assert_eq!(missing_flags, 0);
            let missing_steps = crate::domain::step::Step::ALL
                .iter()
                .filter(|step| !script.contains(step.name()))
                .count();
            assert_eq!(missing_steps, 0);
            let missing_shells = ["bash", "zsh", "fish"]
                .iter()
                .filter(|name| !script.contains(*name))
                .count();
            assert_eq!(missing_shells, 0);
        }
    }

    #[test]
    fn print_writes_the_script() {
        let mut buf = Vec::new();
        assert!(print(&mut buf, Shell::Bash).is_ok());
        assert_eq!(String::from_utf8_lossy(&buf), BASH);
    }

    #[test]
    fn print_propagates_write_errors() {
        let mut writer = crate::test_support::FailingWriter;
        assert!(print(&mut writer, Shell::Fish).is_err());
    }
}
