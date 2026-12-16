//! Argv builders for the nix commands; pure, so they are tested without
//! spawning anything.

use crate::domain::config::RebuildOptions;

/// `sudo -n true`: succeeds only when sudo would not ask for a password.
pub(super) fn sudo_probe() -> Vec<String> {
    vec!["sudo".into(), "-n".into(), "true".into()]
}

/// `sudo -v`: validate (or prompt for) the sudo credentials up front.
pub(super) fn sudo_validate() -> Vec<String> {
    vec!["sudo".into(), "-v".into()]
}

/// `sudo -n -v`: renew the cached credentials only when no prompt is needed.
pub(super) fn sudo_keep_alive() -> Vec<String> {
    vec!["sudo".into(), "-n".into(), "-v".into()]
}

/// `nix flake update --flake <repo>`
pub(super) fn cmd_update(repo: &str) -> Vec<String> {
    vec![
        "nix".into(),
        "flake".into(),
        "update".into(),
        "--flake".into(),
        repo.into(),
    ]
}

/// `/nix/var/nix/profiles/system`: the profile the bootloader reads.
pub(super) const SYSTEM_PROFILE: &str = "/nix/var/nix/profiles/system";

/// `systemd-run` flags that forward the activation environment.
pub(super) const UNIT_ARGS: &[&str] = &[
    "-E",
    "LOCALE_ARCHIVE",
    "-E",
    "NIXOS_INSTALL_BOOTLOADER",
    "-E",
    "NIXOS_NO_CHECK",
    "--collect",
    "--no-ask-password",
    "--quiet",
    "--service-type=exec",
    "--unit=nixos-rebuild-switch-to-configuration",
];

/// `nix build <flake> --print-out-paths --out-link <out>` for the toplevel.
pub(super) fn cmd_build_toplevel(
    repo: &str,
    hostname: &str,
    out_link: &str,
    options: &RebuildOptions,
) -> Vec<String> {
    let mut cmd = vec![
        String::from("nix"),
        String::from("build"),
        format!("{repo}#nixosConfigurations.{hostname}.config.system.build.toplevel"),
        String::from("--print-out-paths"),
        String::from("--out-link"),
        String::from(out_link),
    ];
    if let Some(jobs) = options.jobs {
        cmd.push(String::from("--max-jobs"));
        cmd.push(jobs.to_string());
    }
    if let Some(cores) = options.cores {
        cmd.push(String::from("--cores"));
        cmd.push(cores.to_string());
    }
    if options.rom {
        cmd.push(String::from("--log-format"));
        cmd.push(String::from("internal-json"));
    }
    if options.keep_going {
        cmd.push(String::from("--keep-going"));
    }
    if options.fallback {
        cmd.push(String::from("--fallback"));
    }
    if options.repair {
        cmd.push(String::from("--repair"));
    }
    if options.flake_config {
        cmd.push(String::from("--accept-flake-config"));
    }
    if let Some(builders) = &options.builders {
        cmd.push(String::from("--builders"));
        cmd.push(builders.clone());
    }
    cmd.extend(options.extra_args.iter().cloned());
    cmd
}

/// `sudo nix build --no-link --profile <profile> <toplevel>`.
pub(super) fn cmd_set_profile(toplevel: &str) -> Vec<String> {
    vec![
        String::from("sudo"),
        String::from("nix"),
        String::from("build"),
        String::from("--no-link"),
        String::from("--profile"),
        String::from(SYSTEM_PROFILE),
        String::from(toplevel),
    ]
}

/// `sudo [systemd-run ...] <toplevel>/bin/switch-to-configuration <action>`.
///
/// `NIXOS_INSTALL_BOOTLOADER=1` travels through `env` because `sudo` resets the
/// environment; `systemd-run` only forwards it with `-E`.
pub(super) fn cmd_activation(
    toplevel: &str,
    action: &str,
    options: &RebuildOptions,
    output: &[&str],
    has_systemd: bool,
) -> Vec<String> {
    let mut cmd = vec![String::from("sudo")];
    if options.install_bootloader && action == "boot" {
        cmd.push(String::from("env"));
        cmd.push(String::from("NIXOS_INSTALL_BOOTLOADER=1"));
    }
    if options.systemd_run && has_systemd {
        cmd.push(String::from("systemd-run"));
        cmd.extend(UNIT_ARGS.iter().map(|arg| String::from(*arg)));
        cmd.extend(output.iter().map(|arg| String::from(*arg)));
    }
    cmd.push(format!("{toplevel}/bin/switch-to-configuration"));
    cmd.push(String::from(action));
    cmd
}

/// `systemd-run --version`: its version picks the output flags.
pub(super) fn cmd_systemd_run_version() -> Vec<String> {
    vec![String::from("systemd-run"), String::from("--version")]
}

/// The output flags `systemd-run` needs for `version`, or none when activation
/// runs outside a transient unit.
///
/// `--pipe` ties the unit to the caller, so a dropped session kills activation
/// midway; `--output=cat` (systemd 261+) avoids that.
pub(super) fn systemd_run_args(has_systemd: bool, version: &str) -> &'static [&'static str] {
    if !has_systemd {
        return &[];
    }
    systemd_run_output(Some(version))
}

/// The output flags `systemd-run` needs for `version`.
pub(super) fn systemd_run_output(version: Option<&str>) -> &'static [&'static str] {
    const CAT: &[&str] = &["--wait", "--verbose", "--output=cat"];
    const PIPE: &[&str] = &["--pipe"];
    match version.and_then(systemd_major) {
        Some(major) if major >= 261 => CAT,
        _ => PIPE,
    }
}

/// The major version in `systemd-run --version` output.
fn systemd_major(output: &str) -> Option<u32> {
    output
        .lines()
        .find_map(|line| line.strip_prefix("systemd "))?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

/// `sudo ln -sfn <target> /nix/var/nix/profiles/system`.
pub(super) fn cmd_link_profile(target: &str) -> Vec<String> {
    vec![
        String::from("sudo"),
        String::from("ln"),
        String::from("-sfn"),
        String::from(target),
        String::from(SYSTEM_PROFILE),
    ]
}

/// `nix-env --profile /nix/var/nix/profiles/system --delete-generations +<keep>`
pub(super) fn cmd_prune(keep: u8) -> Vec<String> {
    vec![
        "sudo".into(),
        "nix-env".into(),
        "--profile".into(),
        "/nix/var/nix/profiles/system".into(),
        "--delete-generations".into(),
        format!("+{keep}"),
    ]
}

/// `nix-env --profile … --delete-generations <days>d`.
pub(super) fn cmd_prune_older(days: u32) -> Vec<String> {
    vec![
        "sudo".into(),
        "nix-env".into(),
        "--profile".into(),
        SYSTEM_PROFILE.into(),
        "--delete-generations".into(),
        format!("{days}d"),
    ]
}

/// `nix store gc` (modern replacement for `nix-collect-garbage`).
pub(super) fn cmd_collect_garbage() -> Vec<String> {
    vec!["sudo".into(), "nix".into(), "store".into(), "gc".into()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::config::{RebuildOptions, Rollback};
    use crate::domain::error::Error;
    use crate::system_update::adapters::nix::{NixCli, refresh_sudo_ticket, spawn_keep_alive};
    use crate::system_update::ports::nix::Activation;
    use crate::system_update::ports::nix::Nix as _;
    use crate::test_support::StubRunner;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn sudo_probe_argv() {
        assert_eq!(sudo_probe(), vec!["sudo", "-n", "true"]);
    }

    #[test]
    fn sudo_keep_alive_argv() {
        assert_eq!(sudo_keep_alive(), vec!["sudo", "-n", "-v"]);
    }

    #[test]
    fn sudo_validate_argv() {
        assert_eq!(sudo_validate(), vec!["sudo", "-v"]);
    }

    #[test]
    fn cmd_update_argv() {
        assert_eq!(
            cmd_update("/repo"),
            vec!["nix", "flake", "update", "--flake", "/repo"]
        );
    }

    #[test]
    fn cmd_prune_older_argv() {
        assert_eq!(
            cmd_prune_older(30),
            vec![
                "sudo",
                "nix-env",
                "--profile",
                "/nix/var/nix/profiles/system",
                "--delete-generations",
                "30d"
            ]
        );
    }

    #[test]
    fn cmd_prune_argv() {
        assert_eq!(
            cmd_prune(5),
            vec![
                "sudo",
                "nix-env",
                "--profile",
                "/nix/var/nix/profiles/system",
                "--delete-generations",
                "+5"
            ]
        );
    }

    #[test]
    fn cmd_build_toplevel_argv() {
        assert_eq!(
            cmd_build_toplevel("/repo", "host", "/tmp/out", &RebuildOptions::default()),
            vec![
                "nix",
                "build",
                "/repo#nixosConfigurations.host.config.system.build.toplevel",
                "--print-out-paths",
                "--out-link",
                "/tmp/out"
            ]
        );
    }

    #[test]
    fn cmd_build_toplevel_appends_the_passthrough_flags() {
        let options = RebuildOptions {
            keep_going: true,
            fallback: true,
            repair: true,
            flake_config: true,
            builders: Some(String::from("ssh://builder")),
            extra_args: vec![
                String::from("--option"),
                String::from("x"),
                String::from("1"),
            ],
            ..RebuildOptions::default()
        };
        let cmd = cmd_build_toplevel("/repo", "host", "/tmp/out", &options);
        let tail: Vec<&str> = cmd[cmd.len() - 9..].iter().map(String::as_str).collect();
        assert_eq!(
            tail,
            [
                "--keep-going",
                "--fallback",
                "--repair",
                "--accept-flake-config",
                "--builders",
                "ssh://builder",
                "--option",
                "x",
                "1"
            ]
        );
    }

    #[test]
    fn cmd_build_toplevel_appends_caps_and_the_log_format() {
        let options = RebuildOptions {
            jobs: Some(2),
            cores: Some(4),
            rom: true,
            ..RebuildOptions::default()
        };
        let cmd = cmd_build_toplevel("/repo", "host", "/tmp/out", &options);
        assert_eq!(
            &cmd[cmd.len() - 6..],
            [
                "--max-jobs",
                "2",
                "--cores",
                "4",
                "--log-format",
                "internal-json"
            ]
        );
    }

    #[test]
    fn cmd_set_profile_argv() {
        assert_eq!(
            cmd_set_profile("/nix/store/x-system"),
            vec![
                "sudo",
                "nix",
                "build",
                "--no-link",
                "--profile",
                "/nix/var/nix/profiles/system",
                "/nix/store/x-system"
            ]
        );
    }

    #[test]
    fn cmd_activation_without_bootloader_argv() {
        let cmd = cmd_activation(
            "/nix/store/x-system",
            "test",
            &RebuildOptions::default(),
            &[],
            false,
        );
        assert_eq!(
            cmd,
            vec![
                "sudo",
                "/nix/store/x-system/bin/switch-to-configuration",
                "test"
            ]
        );
    }

    #[test]
    fn cmd_activation_installs_the_bootloader_on_boot() {
        let options = RebuildOptions {
            install_bootloader: true,
            ..RebuildOptions::default()
        };
        let cmd = cmd_activation("/nix/store/x-system", "boot", &options, &[], true);
        assert_eq!(&cmd[..3], ["sudo", "env", "NIXOS_INSTALL_BOOTLOADER=1"]);
        assert_eq!(cmd.last().map(String::as_str), Some("boot"));
    }

    #[test]
    fn cmd_activation_ignores_the_bootloader_flag_for_test() {
        let options = RebuildOptions {
            install_bootloader: true,
            ..RebuildOptions::default()
        };
        let cmd = cmd_activation("/nix/store/x-system", "test", &options, &[], true);
        assert!(
            !cmd.iter()
                .any(|arg| arg.contains("NIXOS_INSTALL_BOOTLOADER"))
        );
    }

    #[test]
    fn systemd_run_output_picks_cat_for_systemd_261() {
        assert_eq!(
            systemd_run_output(Some("systemd 261 (v261-1)")),
            ["--wait", "--verbose", "--output=cat"]
        );
    }

    #[test]
    fn systemd_run_output_falls_back_to_pipe() {
        assert_eq!(systemd_run_output(Some("systemd 252 (252.1)")), ["--pipe"]);
        assert_eq!(systemd_run_output(None), ["--pipe"]);
        assert_eq!(systemd_run_output(Some("garbage")), ["--pipe"]);
    }

    #[test]
    fn systemd_run_args_are_empty_without_systemd() {
        assert_eq!(systemd_run_args(false, "systemd 261"), [""; 0]);
    }

    #[test]
    fn systemd_run_args_use_the_version_with_systemd() {
        assert_eq!(
            systemd_run_args(true, "systemd 261"),
            ["--wait", "--verbose", "--output=cat"]
        );
    }

    #[test]
    fn cmd_activation_wraps_systemd_run_when_available() {
        let options = RebuildOptions {
            systemd_run: true,
            ..RebuildOptions::default()
        };
        let cmd = cmd_activation("/nix/store/x-system", "test", &options, &["--pipe"], true);
        assert!(cmd.contains(&String::from("systemd-run")), "{cmd:?}");
        assert!(cmd.contains(&String::from("--pipe")), "{cmd:?}");
    }

    #[test]
    fn cmd_activation_skips_systemd_run_without_it() {
        let options = RebuildOptions {
            systemd_run: true,
            ..RebuildOptions::default()
        };
        let cmd = cmd_activation("/nix/store/x-system", "test", &options, &["--pipe"], false);
        assert!(!cmd.contains(&String::from("systemd-run")), "{cmd:?}");
    }

    #[test]
    fn cmd_systemd_run_version_argv() {
        assert_eq!(cmd_systemd_run_version(), vec!["systemd-run", "--version"]);
    }

    #[test]
    fn rollback_links_the_profile_and_switches() {
        let runner = StubRunner::new();
        NixCli::new(&runner)
            .rollback("/nix/store/x-system", &RebuildOptions::default())
            .expect("rollback");
    }

    #[test]
    fn rollback_surfaces_a_link_error() {
        let runner =
            StubRunner::new().with_run(|cmd| Ok(i32::from(cmd.iter().any(|arg| arg == "ln"))));
        assert_eq!(
            NixCli::new(&runner)
                .rollback("/nix/store/x-system", &RebuildOptions::default())
                .expect_err("link failure")
                .to_string(),
            "Failed to roll back the system"
        );
    }

    #[test]
    fn rollback_surfaces_a_link_run_error() {
        let runner =
            StubRunner::new().with_run(|cmd| Err(Error::Io(std::io::Error::other(cmd.join(" ")))));
        assert!(
            NixCli::new(&runner)
                .rollback("/nix/store/x-system", &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn rollback_restores_the_profile_when_activation_fails() {
        let dir = crate::system_update::adapters::nix::diff::tests::profiles_dir(
            "rollback-restore",
            &[1, 2],
        );
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&calls);
        let runner = StubRunner::new().with_run(move |cmd| {
            seen.borrow_mut().push(cmd.join(" "));
            Ok(i32::from(cmd.iter().any(|arg| arg == "switch")))
        });
        assert!(
            NixCli::with_profiles(&runner, dir)
                .rollback("/nix/store/x-system", &RebuildOptions::default())
                .is_err()
        );
        let links = calls
            .borrow()
            .iter()
            .filter(|call| call.contains("ln "))
            .count();
        assert_eq!(links, 2, "the profile link must be restored");
    }

    #[test]
    fn rollback_skips_the_restore_without_a_previous_profile() {
        let dir = std::env::temp_dir().join(format!("rx-rollback-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the profiles directory");
        let runner =
            StubRunner::new().with_run(|cmd| Ok(i32::from(cmd.iter().any(|arg| arg == "switch"))));
        assert!(
            NixCli::with_profiles(&runner, dir)
                .rollback("/nix/store/x-system", &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn rollback_surfaces_an_activation_error() {
        let runner = StubRunner::new().with_run(|cmd| {
            if cmd.iter().any(|arg| arg == "switch") {
                Err(Error::Io(std::io::Error::other("activation")))
            } else {
                Ok(0)
            }
        });
        assert!(
            NixCli::new(&runner)
                .rollback("/nix/store/x-system", &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn rollback_target_reads_the_profiles_directory() {
        let dir = crate::system_update::adapters::nix::diff::tests::profiles_dir(
            "adapter-rollback",
            &[1, 2],
        );
        let runner = StubRunner::new();
        let target = NixCli::with_profiles(&runner, dir)
            .rollback_target(Rollback::Previous)
            .expect("previous generation");
        assert!(target.ends_with("system-1-link"), "{target}");
    }

    #[test]
    fn activate_uses_a_named_specialisation() {
        let base = toplevel("specialisation");
        let spec = std::path::Path::new(&base).join("specialisation/gaming");
        std::fs::create_dir_all(spec.join("bin")).expect("create the specialisation");
        std::fs::write(spec.join("bin/switch-to-configuration"), "")
            .expect("write the specialisation switch");
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&calls);
        let runner = StubRunner::new().with_run(move |cmd| {
            seen.borrow_mut().push(cmd.join(" "));
            Ok(0)
        });
        let options = RebuildOptions {
            specialisation: Some(String::from("gaming")),
            ..RebuildOptions::default()
        };
        assert_eq!(
            NixCli::new(&runner)
                .activate(&base, &options)
                .expect("activation"),
            Activation::Switched
        );
        let used_specialisation = calls
            .borrow()
            .iter()
            .filter(|call| call.contains("specialisation/gaming"))
            .count();
        assert_eq!(
            used_specialisation, 2,
            "test and boot use the specialisation"
        );
    }

    #[test]
    fn activate_rejects_a_missing_named_specialisation() {
        let runner = StubRunner::new();
        let options = RebuildOptions {
            specialisation: Some(String::from("nope")),
            ..RebuildOptions::default()
        };
        assert_eq!(
            NixCli::new(&runner)
                .activate(&toplevel("no-spec"), &options)
                .expect_err("missing specialisation")
                .to_string(),
            "The specialisation is not in the built configuration"
        );
    }

    #[test]
    fn activate_ignores_specialisations_when_asked_to() {
        let base = toplevel("no-spec-flag");
        let runner = StubRunner::new();
        let options = RebuildOptions {
            no_specialisation: true,
            ..RebuildOptions::default()
        };
        assert_eq!(
            NixCli::new(&runner)
                .activate(&base, &options)
                .expect("activation"),
            Activation::Switched
        );
    }

    #[test]
    fn activate_follows_the_booted_specialisation() {
        let base = toplevel("booted-spec");
        let spec = std::path::Path::new(&base).join("specialisation/gaming");
        std::fs::create_dir_all(spec.join("bin")).expect("create the specialisation");
        std::fs::write(spec.join("bin/switch-to-configuration"), "")
            .expect("write the specialisation switch");
        let booted = std::env::temp_dir().join(format!("rx-booted-{}", std::process::id()));
        std::fs::write(&booted, "gaming\n").expect("record the booted specialisation");
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&calls);
        let runner = StubRunner::new().with_run(move |cmd| {
            seen.borrow_mut().push(cmd.join(" "));
            Ok(0)
        });
        let nix = NixCli::with_paths(
            &runner,
            std::env::temp_dir().join("rx-profiles-unused"),
            booted,
        );
        assert_eq!(
            nix.activate(&base, &RebuildOptions::default())
                .expect("activation"),
            Activation::Switched
        );
        assert!(
            calls
                .borrow()
                .iter()
                .any(|call| call.contains("specialisation/gaming"))
        );
    }

    #[test]
    fn activate_falls_back_when_the_booted_specialisation_is_gone() {
        let booted = std::env::temp_dir().join(format!("rx-booted-gone-{}", std::process::id()));
        std::fs::write(&booted, "gone\n").expect("record the booted specialisation");
        let runner = StubRunner::new();
        let nix = NixCli::with_paths(
            &runner,
            std::env::temp_dir().join("rx-profiles-unused"),
            booted,
        );
        assert_eq!(
            nix.activate(&toplevel("booted-gone"), &RebuildOptions::default())
                .expect("activation"),
            Activation::Switched
        );
    }

    #[test]
    fn activate_ignores_an_empty_booted_specialisation() {
        let booted = std::env::temp_dir().join(format!("rx-booted-empty-{}", std::process::id()));
        std::fs::write(&booted, "\n").expect("record an empty specialisation");
        let runner = StubRunner::new();
        let nix = NixCli::with_paths(
            &runner,
            std::env::temp_dir().join("rx-profiles-unused"),
            booted,
        );
        assert_eq!(
            nix.activate(&toplevel("booted-empty"), &RebuildOptions::default())
                .expect("activation"),
            Activation::Switched
        );
    }

    #[test]
    fn cmd_link_profile_argv() {
        assert_eq!(
            cmd_link_profile("/nix/var/nix/profiles/system-41-link"),
            vec![
                "sudo",
                "ln",
                "-sfn",
                "/nix/var/nix/profiles/system-41-link",
                "/nix/var/nix/profiles/system"
            ]
        );
    }

    #[test]
    fn prune_older_ok_on_zero() {
        NixCli::new(&StubRunner::new().with_run(|_| Ok(0)))
            .prune_older(30)
            .expect("prune by age");
    }

    #[test]
    fn prune_older_errs_on_nonzero() {
        let err = NixCli::new(&StubRunner::new().with_run(|_| Ok(1)))
            .prune_older(30)
            .expect_err("prune failure");
        assert_eq!(err.to_string(), "Cleanup failed");
    }

    #[test]
    fn prune_older_propagates_run_error() {
        let runner = StubRunner::new().with_run(|_| Err(Error::Io(std::io::Error::other("x"))));
        assert!(NixCli::new(&runner).prune_older(30).is_err());
    }

    #[test]
    fn cmd_collect_garbage_argv() {
        assert_eq!(cmd_collect_garbage(), vec!["sudo", "nix", "store", "gc"]);
    }

    /// A toplevel directory that looks like a built system.
    fn toplevel(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("rx-toplevel-{name}-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("create the toplevel bin directory");
        std::fs::write(bin.join("switch-to-configuration"), "")
            .expect("write the activation switch");
        dir.to_string_lossy().into_owned()
    }

    #[test]
    fn build_system_reads_the_toplevel_from_stdout() {
        let runner = StubRunner::new()
            .with_capture_monitored(|_| Ok((0, String::from("/nix/store/x-system\n"))));
        let options = RebuildOptions {
            rom: true,
            ..RebuildOptions::default()
        };
        assert_eq!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &options)
                .expect("build"),
            "/nix/store/x-system"
        );
    }

    #[test]
    fn build_system_uses_capture_without_rom() {
        let runner = StubRunner::new().with_capture(|_| Ok((0, String::from("/nix/store/y\n"))));
        assert_eq!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &RebuildOptions::default())
                .expect("build"),
            "/nix/store/y"
        );
    }

    #[test]
    fn build_system_errs_on_a_failing_build() {
        let runner = StubRunner::new().with_capture(|_| Ok((1, String::new())));
        assert_eq!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &RebuildOptions::default())
                .expect_err("failed build")
                .to_string(),
            "NixOS rebuild failed"
        );
    }

    #[test]
    fn build_system_errs_without_an_output_path() {
        let runner = StubRunner::new().with_capture(|_| Ok((0, String::new())));
        assert!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn build_system_previews_on_a_dry_run() {
        let runner = StubRunner::new();
        let dry = crate::infra::dry_run::DryRunRunner::new(&runner);
        assert_eq!(
            NixCli::new(&dry)
                .build_system("/repo", "host", &RebuildOptions::default())
                .expect("preview"),
            "/nix/store/<toplevel>"
        );
    }

    #[test]
    fn activate_rejects_a_toplevel_without_the_switch() {
        let runner = StubRunner::new();
        assert_eq!(
            NixCli::new(&runner)
                .activate("/nix/store/missing", &RebuildOptions::default())
                .expect_err("missing switch")
                .to_string(),
            "Failed to activate the new generation"
        );
    }

    #[test]
    fn activate_switches_sets_the_profile_and_boots() {
        let runner = StubRunner::new();
        assert_eq!(
            NixCli::new(&runner)
                .activate(&toplevel("switch"), &RebuildOptions::default())
                .expect("activation"),
            Activation::Switched
        );
    }

    #[test]
    fn activate_stops_when_the_switch_fails() {
        let runner =
            StubRunner::new().with_run(|cmd| Ok(i32::from(cmd.iter().any(|a| a == "test"))));
        assert_eq!(
            NixCli::new(&runner)
                .activate(&toplevel("failed"), &RebuildOptions::default())
                .expect_err("failed activation")
                .to_string(),
            "Failed to activate the new generation"
        );
    }

    #[test]
    fn activate_boots_anyway_when_asked_to_continue() {
        let runner =
            StubRunner::new().with_run(|cmd| Ok(i32::from(cmd.iter().any(|a| a == "test"))));
        let options = RebuildOptions {
            continue_on_activation_failure: true,
            ..RebuildOptions::default()
        };
        assert_eq!(
            NixCli::new(&runner)
                .activate(&toplevel("continue"), &options)
                .expect("activation"),
            Activation::FailedButBooted
        );
    }

    #[test]
    fn activate_surfaces_a_profile_error() {
        let runner =
            StubRunner::new().with_run(|cmd| Ok(i32::from(cmd.iter().any(|a| a == "--profile"))));
        assert!(
            NixCli::new(&runner)
                .activate(&toplevel("profile"), &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn activate_falls_back_when_the_version_probe_fails() {
        let runner = StubRunner::new()
            .with_capture(|_| Err(crate::domain::error::Error::Io(std::io::Error::other("x"))));
        assert_eq!(
            NixCli::new(&runner)
                .activate(&toplevel("probe"), &RebuildOptions::default())
                .expect("activation"),
            Activation::Switched
        );
    }

    #[test]
    fn run_reports_a_dry_run_build_failure() {
        let runner = StubRunner::new()
            .with_is_dry_run(true)
            .with_capture(|_| Err(Error::Io(std::io::Error::other("preview"))));
        assert!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn build_system_surfaces_a_monitor_error() {
        let runner = StubRunner::new()
            .with_capture_monitored(|_| Err(Error::Io(std::io::Error::other("monitor"))));
        let options = RebuildOptions {
            rom: true,
            ..RebuildOptions::default()
        };
        assert!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &options)
                .is_err()
        );
    }

    #[test]
    fn build_system_surfaces_a_capture_error() {
        let runner =
            StubRunner::new().with_capture(|_| Err(Error::Io(std::io::Error::other("capture"))));
        assert!(
            NixCli::new(&runner)
                .build_system("/repo", "host", &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn activate_surfaces_a_run_error() {
        let runner = StubRunner::new().with_run(|_| Err(Error::Io(std::io::Error::other("run"))));
        assert!(
            NixCli::new(&runner)
                .activate(&toplevel("run-error"), &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn activate_surfaces_a_profile_run_error() {
        let runner = StubRunner::new().with_run(|cmd| {
            if cmd.iter().any(|arg| arg == "--profile") {
                Err(Error::Io(std::io::Error::other("profile")))
            } else {
                Ok(0)
            }
        });
        assert!(
            NixCli::new(&runner)
                .activate(&toplevel("profile-run"), &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn activate_surfaces_a_boot_run_error() {
        let runner = StubRunner::new().with_run(|cmd| {
            if cmd.iter().any(|arg| arg == "boot") {
                Err(Error::Io(std::io::Error::other("boot")))
            } else {
                Ok(0)
            }
        });
        assert!(
            NixCli::new(&runner)
                .activate(&toplevel("boot-run"), &RebuildOptions::default())
                .is_err()
        );
    }

    #[test]
    fn activate_surfaces_a_boot_error() {
        let runner =
            StubRunner::new().with_run(|cmd| Ok(i32::from(cmd.iter().any(|arg| arg == "boot"))));
        assert_eq!(
            NixCli::new(&runner)
                .activate(&toplevel("boot-error"), &RebuildOptions::default())
                .expect_err("boot failure")
                .to_string(),
            "Failed to activate the new generation"
        );
    }

    #[test]
    fn diff_system_reports_a_store_error() {
        let runner = StubRunner::new();
        assert_eq!(
            NixCli::new(&runner)
                .diff_system("/nix/store/missing-system", false)
                .expect_err("missing store path")
                .to_string(),
            "Failed to compute closure diff"
        );
    }

    #[test]
    fn password_pending_true_when_sudo_would_prompt() {
        let runner = StubRunner::new().with_probe(|_| Ok(1));
        assert!(NixCli::new(&runner).password_pending().expect("sudo probe"));
    }

    #[test]
    fn password_pending_false_when_credentials_are_cached() {
        let runner = StubRunner::new().with_probe(|_| Ok(0));
        assert!(!NixCli::new(&runner).password_pending().expect("sudo probe"));
    }

    #[test]
    fn password_pending_true_when_the_probe_errors() {
        let runner = StubRunner::new().with_probe(|_| Err(Error::Io(std::io::Error::other("x"))));
        assert!(NixCli::new(&runner).password_pending().expect("sudo probe"));
    }

    #[test]
    fn keep_alive_refreshes_until_the_probe_fails() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&calls);
        let handle = spawn_keep_alive(
            std::time::Duration::ZERO,
            Box::new(move || counter.fetch_add(1, Ordering::SeqCst) < 2),
        );
        handle.join().expect("keep-alive thread");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn refresh_sudo_ticket_reports_the_probe_outcome() {
        let _ = refresh_sudo_ticket();
    }

    #[test]
    fn refresh_credentials_ok_on_zero() {
        let runner = StubRunner::new();
        assert!(NixCli::new(&runner).refresh_credentials().is_ok());
    }

    #[test]
    fn refresh_credentials_errs_on_nonzero() {
        let runner = StubRunner::new().with_run(|_| Ok(1));
        let err = NixCli::new(&runner)
            .refresh_credentials()
            .expect_err("refused password");
        assert_eq!(err.to_string(), "Failed to obtain sudo credentials");
    }

    #[test]
    fn refresh_credentials_propagates_run_error() {
        let runner = StubRunner::new().with_run(|_| Err(Error::Io(std::io::Error::other("x"))));
        let err = NixCli::new(&runner)
            .refresh_credentials()
            .expect_err("run error");
        assert!(err.to_string().contains("IO error"));
    }

    #[test]
    fn update_ok_on_zero() {
        let runner = StubRunner::new();
        assert!(NixCli::new(&runner).update("/repo", None).is_ok());
    }

    #[test]
    fn update_runs_the_configured_command_at_the_repo_root() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let recorder = Rc::clone(&seen);
        let runner = StubRunner::new().with_run_in(move |dir, cmd| {
            recorder.borrow_mut().push(dir.to_owned());
            recorder.borrow_mut().extend_from_slice(cmd);
            Ok(0)
        });
        let command = vec![String::from("tack"), String::from("update")];
        assert!(NixCli::new(&runner).update("/repo", Some(&command)).is_ok());
        assert_eq!(seen.borrow().join(" "), "/repo tack update");
    }

    #[test]
    fn update_errs_when_the_configured_command_fails() {
        let runner = StubRunner::new().with_run_in(|_, _| Ok(1));
        let command = vec![String::from("tack")];
        let err = NixCli::new(&runner)
            .update("/repo", Some(&command))
            .expect_err("custom command failure");
        assert_eq!(err.to_string(), "Failed to update flake inputs");
    }

    #[test]
    fn update_propagates_a_configured_command_run_error() {
        let runner =
            StubRunner::new().with_run_in(|_, _| Err(Error::Io(std::io::Error::other("x"))));
        let command = vec![String::from("tack")];
        let err = NixCli::new(&runner)
            .update("/repo", Some(&command))
            .expect_err("run error");
        assert!(err.to_string().contains("IO error"));
    }

    #[test]
    fn update_errs_on_nonzero() {
        let runner = StubRunner::new().with_run(|_| Ok(1));
        let err = NixCli::new(&runner)
            .update("/repo", None)
            .expect_err("update failure");
        assert_eq!(err.to_string(), "Failed to update flake inputs");
    }

    #[test]
    fn update_propagates_run_error() {
        let runner = StubRunner::new().with_run(|_| Err(Error::Io(std::io::Error::other("x"))));
        let err = NixCli::new(&runner)
            .update("/repo", None)
            .expect_err("run error");
        assert!(err.to_string().contains("IO error"));
    }

    #[test]
    fn prune_ok_on_zero() {
        let runner = StubRunner::new();
        assert!(NixCli::new(&runner).prune(5).is_ok());
    }

    #[test]
    fn prune_errs_on_nonzero() {
        let runner = StubRunner::new().with_run(|_| Ok(1));
        let err = NixCli::new(&runner).prune(5).expect_err("prune failure");
        assert_eq!(err.to_string(), "Cleanup failed");
    }

    #[test]
    fn prune_propagates_run_error() {
        let runner = StubRunner::new().with_run(|_| Err(Error::Io(std::io::Error::other("x"))));
        let err = NixCli::new(&runner).prune(5).expect_err("run error");
        assert!(err.to_string().contains("IO error"));
    }

    #[test]
    fn collect_garbage_ok_on_zero() {
        let runner = StubRunner::new();
        assert!(NixCli::new(&runner).collect_garbage().is_ok());
    }

    #[test]
    fn collect_garbage_errs_on_nonzero() {
        let runner = StubRunner::new().with_run(|_| Ok(1));
        let err = NixCli::new(&runner)
            .collect_garbage()
            .expect_err("gc failure");
        assert_eq!(err.to_string(), "Cleanup failed");
    }

    #[test]
    fn collect_garbage_propagates_run_error() {
        let runner = StubRunner::new().with_run(|_| Err(Error::Io(std::io::Error::other("x"))));
        let err = NixCli::new(&runner)
            .collect_garbage()
            .expect_err("run error");
        assert!(err.to_string().contains("IO error"));
    }

    #[test]
    fn diff_closures_previews_the_in_process_diff_on_a_dry_run() {
        let runner = StubRunner::new();
        let dry = crate::infra::dry_run::DryRunRunner::new(&runner);
        assert_eq!(
            NixCli::new(&dry)
                .diff_closures(false)
                .expect("dry-run preview"),
            "$ dix diff --diff (two newest generations in /nix/var/nix/profiles)"
        );
    }

    #[test]
    fn diff_closures_previews_the_full_mode_on_a_dry_run() {
        let runner = StubRunner::new();
        let dry = crate::infra::dry_run::DryRunRunner::new(&runner);
        assert_eq!(
            NixCli::new(&dry)
                .diff_closures(true)
                .expect("dry-run preview"),
            "$ dix diff --diff=full (two newest generations in /nix/var/nix/profiles)"
        );
    }

    #[test]
    fn diff_closures_propagates_a_missing_profiles_directory() {
        let runner = StubRunner::new();
        let err = NixCli::with_profiles(&runner, std::path::PathBuf::from("/nonexistent"))
            .diff_closures(false)
            .expect_err("missing profiles directory");
        assert!(err.to_string().contains("IO error"));
    }
}
