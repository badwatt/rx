use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::domain::config::{Pipeline, RebuildOptions, Rollback, Step};
use crate::system_update::ports::nix::Activation;
// ------------------------------------------------------------------
// Named defaults (shared, so their branches merge across tests)
// ------------------------------------------------------------------

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn yes_is_repo(_: &str) -> Result<bool, Error> {
    Ok(true)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_str(_: &str) -> Result<(), Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn no_changes(_: &str) -> Result<String, Error> {
    Ok(String::new())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_update(_: &str, _: Option<&[String]>) -> Result<(), Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_build(_: &str, _: &str, _: RebuildOptions) -> Result<String, Error> {
    Ok(String::from("/nix/store/hash-nixos-system-host"))
}

fn build_errs(_: &str, _: &str, _: RebuildOptions) -> Result<String, Error> {
    Err(Error::RebuildFailed)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_diff(_: &str, _: bool) -> Result<String, Error> {
    Ok(String::from("<<< a\n>>> b\n"))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn switched(_: &str, _: RebuildOptions) -> Result<Activation, Error> {
    Ok(Activation::Switched)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn previous_generation(_: Rollback) -> Result<String, Error> {
    Ok(String::from("/nix/store/hash-nixos-system-previous"))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn rolled_back(_: &str, _: RebuildOptions) -> Result<(), Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_prune(_: u8) -> Result<(), Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_prune_older(_: u32) -> Result<(), Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn ok_gc() -> Result<(), Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn no_diff() -> Result<String, Error> {
    Ok(String::new())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "mock must match the port trait signature"
)]
fn no_password_pending() -> Result<bool, Error> {
    Ok(false)
}

fn pull_errs(_: &str) -> Result<(), Error> {
    Err(Error::GitPullFailed)
}

// ------------------------------------------------------------------
// Mock ports
// ------------------------------------------------------------------

type IsRepoFn = Box<dyn Fn(&str) -> Result<bool, Error>>;
type StrFn = Box<dyn Fn(&str) -> Result<(), Error>>;
type UpdateFn = Box<dyn Fn(&str, Option<&[String]>) -> Result<(), Error>>;
type ChangesFn = Box<dyn Fn(&str) -> Result<String, Error>>;

struct MockRepo {
    is_repo: IsRepoFn,
    pull: StrFn,
    changes: ChangesFn,
    add_all: StrFn,
}

impl Repo for MockRepo {
    fn is_repo(&self, repo: &str) -> Result<bool, Error> {
        (self.is_repo)(repo)
    }
    fn pull(&self, repo: &str) -> Result<(), Error> {
        (self.pull)(repo)
    }
    fn changes(&self, repo: &str) -> Result<String, Error> {
        (self.changes)(repo)
    }
    fn add_all(&self, repo: &str) -> Result<(), Error> {
        (self.add_all)(repo)
    }
}

impl Default for MockRepo {
    fn default() -> Self {
        Self {
            is_repo: Box::new(yes_is_repo),
            pull: Box::new(ok_str),
            changes: Box::new(no_changes),
            add_all: Box::new(ok_str),
        }
    }
}

type BuildFn = Box<dyn Fn(&str, &str, RebuildOptions) -> Result<String, Error>>;
type DiffSystemFn = Box<dyn Fn(&str, bool) -> Result<String, Error>>;
type ActivateFn = Box<dyn Fn(&str, RebuildOptions) -> Result<Activation, Error>>;
type TargetFn = Box<dyn Fn(Rollback) -> Result<String, Error>>;
type RollbackFn = Box<dyn Fn(&str, RebuildOptions) -> Result<(), Error>>;
type PendingFn = Box<dyn Fn() -> Result<bool, Error>>;
type RefreshFn = Box<dyn Fn() -> Result<(), Error>>;
type PruneFn = Box<dyn Fn(u8) -> Result<(), Error>>;
type PruneOlderFn = Box<dyn Fn(u32) -> Result<(), Error>>;
type GcFn = Box<dyn Fn() -> Result<(), Error>>;
type DiffFn = Box<dyn Fn() -> Result<String, Error>>;

struct MockNix {
    update: UpdateFn,
    build: BuildFn,
    diff_system: DiffSystemFn,
    activate: ActivateFn,
    rollback_target: TargetFn,
    rollback: RollbackFn,
    password_pending: PendingFn,
    refresh_credentials: RefreshFn,
    prune: PruneFn,
    prune_older: PruneOlderFn,
    gc: GcFn,
    diff: DiffFn,
}

impl Nix for MockNix {
    fn update(&self, repo: &str, command: Option<&[String]>) -> Result<(), Error> {
        (self.update)(repo, command)
    }
    fn build_system(
        &self,
        repo: &str,
        hostname: &str,
        options: &RebuildOptions,
    ) -> Result<String, Error> {
        (self.build)(repo, hostname, options.clone())
    }
    fn diff_system(&self, toplevel: &str, full: bool) -> Result<String, Error> {
        (self.diff_system)(toplevel, full)
    }
    fn activate(&self, toplevel: &str, options: &RebuildOptions) -> Result<Activation, Error> {
        (self.activate)(toplevel, options.clone())
    }
    fn rollback_target(&self, target: Rollback) -> Result<String, Error> {
        (self.rollback_target)(target)
    }
    fn rollback(&self, generation: &str, options: &RebuildOptions) -> Result<(), Error> {
        (self.rollback)(generation, options.clone())
    }
    fn password_pending(&self) -> Result<bool, Error> {
        (self.password_pending)()
    }
    fn refresh_credentials(&self) -> Result<(), Error> {
        (self.refresh_credentials)()
    }
    fn prune(&self, keep: u8) -> Result<(), Error> {
        (self.prune)(keep)
    }
    fn prune_older(&self, days: u32) -> Result<(), Error> {
        (self.prune_older)(days)
    }
    fn collect_garbage(&self) -> Result<(), Error> {
        (self.gc)()
    }
    fn diff_closures(&self, _full: bool) -> Result<String, Error> {
        (self.diff)()
    }
}

impl Default for MockNix {
    fn default() -> Self {
        Self {
            update: Box::new(ok_update),
            build: Box::new(ok_build),
            diff_system: Box::new(ok_diff),
            activate: Box::new(switched),
            rollback_target: Box::new(previous_generation),
            rollback: Box::new(rolled_back),
            password_pending: Box::new(no_password_pending),
            refresh_credentials: Box::new(ok_gc),
            prune: Box::new(ok_prune),
            prune_older: Box::new(ok_prune_older),
            gc: Box::new(ok_gc),
            diff: Box::new(no_diff),
        }
    }
}

// ------------------------------------------------------------------
// Mock UI
// ------------------------------------------------------------------

type TitleFn = Box<dyn Fn(&str) -> Result<(), Error>>;
type ProgressFn = Box<dyn Fn(State, &str) -> Result<(), Error>>;
type ConfirmFn = Box<dyn Fn(bool, Option<&str>) -> Result<bool, Error>>;
type MsgFn = Box<dyn Fn(&str) -> Result<(), Error>>;
type ConfigFn = Box<dyn Fn(&Config) -> Result<(), Error>>;

struct MockUi {
    title: TitleFn,
    progress: ProgressFn,
    confirm: ConfirmFn,
    success: MsgFn,
    output: MsgFn,
    config: ConfigFn,
}

impl UserIo for MockUi {
    fn title(&self, text: &str) -> Result<(), Error> {
        (self.title)(text)
    }
    fn progress(&self, state: State, msg: &str) -> Result<(), Error> {
        (self.progress)(state, msg)
    }
    fn confirm(&self, default: bool, msg: Option<&str>) -> Result<bool, Error> {
        (self.confirm)(default, msg)
    }
    fn success(&self, msg: &str) -> Result<(), Error> {
        (self.success)(msg)
    }
    fn output(&self, text: &str) -> Result<(), Error> {
        (self.output)(text)
    }
    fn config(&self, config: &Config) -> Result<(), Error> {
        (self.config)(config)
    }
}

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    fn record(&self, msg: &str) {
        self.0.borrow_mut().push(msg.to_owned());
    }
    fn contains(&self, needle: &str) -> bool {
        self.0.borrow().iter().any(|m| m.contains(needle))
    }
    fn position(&self, needle: &str) -> Option<usize> {
        self.0.borrow().iter().position(|m| m.contains(needle))
    }
    fn last_position(&self, needle: &str) -> Option<usize> {
        self.0.borrow().iter().rposition(|m| m.contains(needle))
    }
}

fn default_config() -> Config {
    Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: false,
        },
        repo: String::from("r"),
        hostname: Some(String::from("h")),
        keep: 1,
        yes: false,
        dry_run: false,
        rom: true,
        diff_full: false,
        install_bootloader: false,
        no_systemd_run: false,
        continue_on_activation_failure: false,
        keep_since: None,
        keep_going: false,
        fallback: false,
        repair: false,
        flake_settings: false,
        builders: None,
        extra_args: Vec::new(),
        specialisation: None,
        no_specialisation: false,
        rollback: Rollback::No,

        jobs: None,
        cores: None,
        update_command: None,
    }
}

/// UI where every method succeeds; confirm/error/success/output are logged.
fn ok_ui(log: &Log) -> MockUi {
    let confirm_log = log.clone();
    let title_log = log.clone();
    let progress_log = log.clone();
    let success_log = log.clone();
    let output_log = log.clone();
    MockUi {
        title: Box::new(move |text| {
            title_log.record(text);
            Ok(())
        }),
        progress: Box::new(move |state, msg| {
            progress_log.record(&format!("{state:?} {msg}"));
            Ok(())
        }),
        confirm: Box::new(move |_, _| {
            confirm_log.record("confirm");
            Ok(true)
        }),
        success: Box::new(move |m| {
            success_log.record(m);
            Ok(())
        }),
        output: Box::new(move |m| {
            output_log.record(m);
            Ok(())
        }),
        config: Box::new(|_| Ok(())),
    }
}

fn title_fails_on(text: &str) -> MockUi {
    let text = text.to_owned();
    MockUi {
        title: Box::new(move |t| {
            if t == text {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    }
}

fn repo_with_changes() -> MockRepo {
    MockRepo {
        changes: Box::new(|_| Ok(String::from(" M file\n"))),
        ..MockRepo::default()
    }
}

fn pending_errs() -> Result<bool, Error> {
    Err(Error::PasswordFailed)
}

fn refresh_errs() -> Result<(), Error> {
    Err(Error::PasswordFailed)
}

/// Run with the default (all-ok) ports.
fn run_ok(config: &Config, ui: &dyn UserIo) -> Result<(), Error> {
    run(config, &MockRepo::default(), &MockNix::default(), ui)
}

// ------------------------------------------------------------------
// happy paths
// ------------------------------------------------------------------

#[test]
fn run_confirm_false_returns_early_ok() {
    let log = Log::default();
    let ui = MockUi {
        confirm: Box::new(|_, _| Ok(false)),
        ..ok_ui(&log)
    };
    assert!(run_ok(&default_config(), &ui).is_ok());
    assert!(log.contains("Aborted."));
}

#[test]
fn run_reports_idle_when_the_prompt_is_declined() {
    let log = Log::default();
    let ui = MockUi {
        confirm: Box::new(|_, _| Ok(false)),
        ..ok_ui(&log)
    };
    assert!(run_ok(&default_config(), &ui).is_ok());
    assert!(log.contains("Idle"));
    assert!(!log.contains("Done"));
}

#[test]
fn run_reports_idle_when_staging_is_declined() {
    let log = Log::default();
    let ui = MockUi {
        confirm: Box::new(|_, msg| if msg.is_some() { Ok(false) } else { Ok(true) }),
        ..ok_ui(&log)
    };
    assert!(
        run(
            &default_config(),
            &repo_with_changes(),
            &MockNix::default(),
            &ui
        )
        .is_ok()
    );
    assert!(log.contains("Idle"));
}

#[test]
fn run_invalid_config_claims_no_state() {
    let log = Log::default();
    let config = Config {
        repo: String::new(),
        ..default_config()
    };
    assert!(run_ok(&config, &ok_ui(&log)).is_err());
    assert!(!log.contains("Working"));
    assert!(!log.contains("Failed"));
}

#[test]
fn run_yes_true_skips_top_confirmation() {
    let log = Log::default();
    let config = Config {
        yes: true,
        ..default_config()
    };
    assert!(run_ok(&config, &ok_ui(&log)).is_ok());
    assert!(!log.contains("confirm"));
}

#[test]
fn run_yes_true_skips_stage_confirmation() {
    let log = Log::default();
    let config = Config {
        yes: true,
        ..default_config()
    };
    let repo = repo_with_changes();
    assert!(run(&config, &repo, &MockNix::default(), &ok_ui(&log)).is_ok());
    assert!(log.contains("Changes added to git stage successfully"));
    assert!(!log.contains("confirm"));
}

#[test]
fn run_no_git_changes_skips_stage() {
    let log = Log::default();
    assert!(run_ok(&default_config(), &ok_ui(&log)).is_ok());
    assert!(!log.contains("Changes added"));
}

#[test]
fn run_update_and_diff_true_runs_extra_commands() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: true,
            diff: true,
        },
        ..default_config()
    };
    assert!(run_ok(&config, &ok_ui(&Log::default())).is_ok());
}

#[test]
fn run_passes_the_update_command_to_the_port() {
    let seen = Rc::new(RefCell::new(String::new()));
    let recorder = Rc::clone(&seen);
    let config = Config {
        pipeline: Pipeline::Default {
            update: true,
            diff: false,
        },
        update_command: Some(vec![String::from("tack"), String::from("update")]),
        ..default_config()
    };
    let nix = MockNix {
        update: Box::new(move |repo, command| {
            let mut seen = recorder.borrow_mut();
            seen.push_str(repo);
            seen.push(' ');
            seen.push_str(&command.expect("configured command").join(" "));
            Ok(())
        }),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_ok());
    assert_eq!(seen.borrow().as_str(), "r tack update");
}

#[test]
fn run_stage_add_success_prints_success() {
    let log = Log::default();
    let repo = repo_with_changes();
    assert!(run(&default_config(), &repo, &MockNix::default(), &ok_ui(&log)).is_ok());
    assert!(log.contains("Changes added to git stage successfully"));
}

#[test]
fn run_stage_decline_aborts_before_rebuild() {
    let log = Log::default();
    let ui = MockUi {
        confirm: Box::new(|_, msg| if msg.is_some() { Ok(false) } else { Ok(true) }),
        ..ok_ui(&log)
    };
    let repo = repo_with_changes();
    // If the rebuild ran, this mock would fail the whole workflow.
    let nix = MockNix {
        build: Box::new(build_errs),
        ..MockNix::default()
    };
    assert!(run(&default_config(), &repo, &nix, &ui).is_ok());
    assert!(log.contains("Changes not added to stage"));
}

#[test]
fn run_stage_add_failure_returns_git_add_failed() {
    let repo = MockRepo {
        changes: Box::new(|_| Ok(String::from(" M file\n"))),
        add_all: Box::new(|_| Err(Error::GitAddFailed)),
        ..MockRepo::default()
    };
    let err = run(
        &default_config(),
        &repo,
        &MockNix::default(),
        &ok_ui(&Log::default()),
    )
    .expect_err("add failure");
    assert_eq!(err.to_string(), "Failed to add changes to the stage");
}

#[test]
fn run_stage_add_spawn_failure_propagates_the_io_error() {
    let repo = MockRepo {
        changes: Box::new(|_| Ok(String::from(" M file\n"))),
        add_all: Box::new(|_| Err(Error::Io(std::io::Error::other("boom")))),
        ..MockRepo::default()
    };
    let err = run(
        &default_config(),
        &repo,
        &MockNix::default(),
        &ok_ui(&Log::default()),
    )
    .expect_err("add spawn failure");
    assert!(err.to_string().contains("IO error"));
}

// ------------------------------------------------------------------
// pull / repo errors
// ------------------------------------------------------------------

#[test]
fn run_git_pull_non_zero_returns_git_pull_failed() {
    let repo = MockRepo {
        pull: Box::new(pull_errs),
        ..MockRepo::default()
    };
    let err = run(
        &default_config(),
        &repo,
        &MockNix::default(),
        &ok_ui(&Log::default()),
    )
    .expect_err("pull failure");
    assert_eq!(err.to_string(), "Failed to pull changes");
}

#[test]
fn run_not_a_git_repo_returns_error() {
    let repo = MockRepo {
        is_repo: Box::new(|_| Ok(false)),
        ..MockRepo::default()
    };
    assert!(
        run(
            &default_config(),
            &repo,
            &MockNix::default(),
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_is_repo_error_propagates() {
    let repo = MockRepo {
        is_repo: Box::new(|_| Err(Error::NotAGitRepo)),
        ..MockRepo::default()
    };
    assert!(
        run(
            &default_config(),
            &repo,
            &MockNix::default(),
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

// ------------------------------------------------------------------
// error propagation — top-level UI calls
// ------------------------------------------------------------------

#[test]
fn run_title_error_propagates_from_first_call() {
    let ui = MockUi {
        title: Box::new(|_| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_config_error_propagates() {
    let ui = MockUi {
        config: Box::new(|_| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_confirm_error_propagates() {
    let ui = MockUi {
        confirm: Box::new(|_, _| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_invalid_config_returns_error() {
    let config = Config {
        repo: String::new(),
        ..default_config()
    };
    assert!(run_ok(&config, &ok_ui(&Log::default())).is_err());
}

// ------------------------------------------------------------------
// OSC 7501 state reports
// ------------------------------------------------------------------

#[test]
fn run_reports_working_rebuilding_and_done() {
    let log = Log::default();
    assert!(run_ok(&default_config(), &ok_ui(&log)).is_ok());
    assert!(log.contains("Working"));
    assert!(log.contains("Rebuilding"));
    assert!(log.contains("Done"));
}

#[test]
fn run_reports_blocked_permission_before_the_prompt() {
    let log = Log::default();
    assert!(run_ok(&default_config(), &ok_ui(&log)).is_ok());
    assert!(log.contains("BlockedPermission"));
}

#[test]
fn run_yes_skips_blocked_permission() {
    let log = Log::default();
    let config = Config {
        yes: true,
        ..default_config()
    };
    assert!(run_ok(&config, &ok_ui(&log)).is_ok());
    assert!(!log.contains("BlockedPermission"));
}

#[test]
fn run_rebuild_pipes_through_rom_when_configured() {
    let seen = Rc::new(std::cell::Cell::new(false));
    let recorder = Rc::clone(&seen);
    let config = Config {
        rom: true,
        diff_full: false,
        install_bootloader: false,
        no_systemd_run: false,
        continue_on_activation_failure: false,
        keep_since: None,
        keep_going: false,
        fallback: false,
        repair: false,
        flake_settings: false,
        builders: None,
        extra_args: Vec::new(),
        specialisation: None,
        no_specialisation: false,
        rollback: Rollback::No,

        ..default_config()
    };
    let nix = MockNix {
        build: Box::new(move |_, _, options| {
            recorder.set(options.rom);
            Ok(String::from("/nix/store/hash-nixos-system-host"))
        }),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_ok());
    assert!(seen.get());
}

#[test]
fn run_reports_failed_when_a_step_fails() {
    let log = Log::default();
    let nix = MockNix {
        build: Box::new(build_errs),
        ..MockNix::default()
    };
    assert!(run(&default_config(), &MockRepo::default(), &nix, &ok_ui(&log)).is_err());
    assert!(log.contains("Failed"));
}

#[test]
fn run_start_progress_error_propagates() {
    let ui = MockUi {
        progress: Box::new(|_, _| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_done_progress_error_propagates() {
    let ui = MockUi {
        progress: Box::new(|state, _| {
            if state == State::Done {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_blocked_progress_error_propagates() {
    let ui = MockUi {
        progress: Box::new(|state, _| {
            if state == State::BlockedPermission {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_rebuild_progress_error_propagates() {
    let ui = MockUi {
        progress: Box::new(|_, msg| {
            if msg.contains("Rebuilding") {
                Err(Error::RebuildFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_failed_progress_error_keeps_the_step_error() {
    let nix = MockNix {
        build: Box::new(build_errs),
        ..MockNix::default()
    };
    let ui = MockUi {
        progress: Box::new(|state, _| {
            if state == State::Failed {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    let err = run(&default_config(), &MockRepo::default(), &nix, &ui)
        .expect_err("rebuild failure must win");
    assert_eq!(err.to_string(), "NixOS rebuild failed");
}

#[test]
fn run_reports_blocked_auth_when_sudo_will_prompt() {
    let log = Log::default();
    let nix = MockNix {
        password_pending: Box::new(|| Ok(true)),
        ..MockNix::default()
    };
    assert!(run(&default_config(), &MockRepo::default(), &nix, &ok_ui(&log)).is_ok());
    assert!(log.contains("BlockedAuth"));
}

#[test]
fn run_skips_blocked_auth_when_credentials_are_cached() {
    let log = Log::default();
    assert!(run_ok(&default_config(), &ok_ui(&log)).is_ok());
    assert!(!log.contains("BlockedAuth"));
}

#[test]
fn run_clears_blocked_permission_after_the_prompt() {
    let log = Log::default();
    assert!(run_ok(&default_config(), &ok_ui(&log)).is_ok());
    let blocked = log.position("BlockedPermission").expect("blocked report");
    let cleared = log.last_position("Working").expect("working report");
    assert!(blocked < cleared);
}

#[test]
fn run_clears_blocked_auth_after_the_password() {
    let log = Log::default();
    let nix = MockNix {
        password_pending: Box::new(|| Ok(true)),
        ..MockNix::default()
    };
    assert!(run(&default_config(), &MockRepo::default(), &nix, &ok_ui(&log)).is_ok());
    let blocked = log.position("BlockedAuth").expect("blocked report");
    let cleared = log.last_position("Working").expect("working report");
    assert!(blocked < cleared);
}

#[test]
fn run_idle_progress_error_propagates() {
    let ui = MockUi {
        confirm: Box::new(|_, _| Ok(false)),
        progress: Box::new(|state, _| {
            if state == State::Idle {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_post_prompt_progress_error_propagates() {
    let calls = Rc::new(std::cell::Cell::new(0usize));
    let counter = Rc::clone(&calls);
    let ui = MockUi {
        progress: Box::new(move |_, _| {
            let n = counter.get() + 1;
            counter.set(n);
            if n == 3 {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_stage_blocked_progress_error_propagates() {
    let repo = repo_with_changes();
    let ui = MockUi {
        progress: Box::new(|_, msg| {
            if msg.contains("staging") {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &repo, &MockNix::default(), &ui).is_err());
}

#[test]
fn run_stage_working_progress_error_propagates() {
    let repo = repo_with_changes();
    let ui = MockUi {
        progress: Box::new(|_, msg| {
            if msg.contains("Staging") {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &repo, &MockNix::default(), &ui).is_err());
}

#[test]
fn run_credentials_error_propagates() {
    let nix = MockNix {
        password_pending: Box::new(|| Ok(true)),
        refresh_credentials: Box::new(refresh_errs),
        ..MockNix::default()
    };
    let err = run(
        &default_config(),
        &MockRepo::default(),
        &nix,
        &ok_ui(&Log::default()),
    )
    .expect_err("refused password must abort");
    assert_eq!(err.to_string(), "Failed to obtain sudo credentials");
}

#[test]
fn run_dry_run_never_probes_or_refreshes_sudo() {
    let config = Config {
        dry_run: true,
        ..default_config()
    };
    let nix = MockNix {
        // Any probe or refresh would fail the run.
        password_pending: Box::new(pending_errs),
        refresh_credentials: Box::new(refresh_errs),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_ok());
}

#[test]
fn run_password_pending_error_propagates() {
    let nix = MockNix {
        password_pending: Box::new(pending_errs),
        ..MockNix::default()
    };
    assert!(
        run(
            &default_config(),
            &MockRepo::default(),
            &nix,
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_blocked_auth_progress_error_propagates() {
    let nix = MockNix {
        password_pending: Box::new(|| Ok(true)),
        ..MockNix::default()
    };
    let ui = MockUi {
        progress: Box::new(|state, _| {
            if state == State::BlockedAuth {
                Err(Error::GitPullFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &MockRepo::default(), &nix, &ui).is_err());
}

#[test]
fn run_password_clear_progress_error_propagates() {
    let nix = MockNix {
        password_pending: Box::new(|| Ok(true)),
        ..MockNix::default()
    };
    let ui = MockUi {
        progress: Box::new(|state, msg| {
            if state == State::Working && msg.contains("Activating") {
                Err(Error::RebuildFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &MockRepo::default(), &nix, &ui).is_err());
}

#[test]
fn run_password_prompt_failure_keeps_the_step_error() {
    let nix = MockNix {
        password_pending: Box::new(|| Ok(true)),
        activate: Box::new(|_, _| Err(Error::ActivateFailed)),
        ..MockNix::default()
    };
    let err = run(
        &default_config(),
        &MockRepo::default(),
        &nix,
        &ok_ui(&Log::default()),
    )
    .expect_err("activation failure must win");
    assert_eq!(err.to_string(), "Failed to activate the new generation");
}

#[test]
fn run_stage_reports_blocked_permission_before_the_prompt() {
    let log = Log::default();
    let repo = repo_with_changes();
    assert!(run(&default_config(), &repo, &MockNix::default(), &ok_ui(&log)).is_ok());
    assert!(log.contains("BlockedPermission"));
}

// ------------------------------------------------------------------
// per-step error propagation
// ------------------------------------------------------------------

#[test]
fn run_pull_title_error_propagates() {
    assert!(run_ok(&default_config(), &title_fails_on("Git Pull")).is_err());
}

#[test]
fn run_flake_title_error_propagates() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: true,
            diff: false,
        },
        ..default_config()
    };
    assert!(run_ok(&config, &title_fails_on("Nix Update")).is_err());
}

#[test]
fn run_flake_error_propagates() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: true,
            diff: false,
        },
        ..default_config()
    };
    let nix = MockNix {
        update: Box::new(|_, _| Err(Error::FlakeUpdateFailed)),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_stage_changes_error_propagates() {
    let repo = MockRepo {
        changes: Box::new(|_| Err(Error::GitStatusFailed)),
        ..MockRepo::default()
    };
    assert!(
        run(
            &default_config(),
            &repo,
            &MockNix::default(),
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_stage_title_error_propagates() {
    let repo = repo_with_changes();
    assert!(
        run(
            &default_config(),
            &repo,
            &MockNix::default(),
            &title_fails_on("Git Changes")
        )
        .is_err()
    );
}

#[test]
fn run_stage_output_error_propagates() {
    let repo = repo_with_changes();
    let ui = MockUi {
        output: Box::new(|_| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &repo, &MockNix::default(), &ui).is_err());
}

#[test]
fn run_stage_confirm_error_propagates() {
    let repo = repo_with_changes();
    let ui = MockUi {
        confirm: Box::new(|_, msg| {
            if msg.is_some() {
                Err(Error::GitPullFailed)
            } else {
                Ok(true)
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &repo, &MockNix::default(), &ui).is_err());
}

#[test]
fn run_stage_decline_ignores_abort_message_write_error() {
    let calls = Rc::new(std::cell::Cell::new(0usize));
    let counter = Rc::clone(&calls);
    let ui = MockUi {
        confirm: Box::new(|_, msg| if msg.is_some() { Ok(false) } else { Ok(true) }),
        output: Box::new(move |_| {
            let n = counter.get() + 1;
            counter.set(n);
            if n == 1 {
                Ok(())
            } else {
                Err(Error::GitPullFailed)
            }
        }),
        ..ok_ui(&Log::default())
    };
    let repo = repo_with_changes();
    assert!(run(&default_config(), &repo, &MockNix::default(), &ui).is_ok());
}

#[test]
fn run_stage_add_success_output_error_propagates() {
    let repo = repo_with_changes();
    let ui = MockUi {
        success: Box::new(|_| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &repo, &MockNix::default(), &ui).is_err());
}

#[test]
fn run_rebuild_title_error_propagates() {
    assert!(run_ok(&default_config(), &title_fails_on("NixOS Rebuild")).is_err());
}

#[test]
fn run_reports_a_progress_error_while_activating() {
    let ui = MockUi {
        progress: Box::new(|state, msg| {
            if state == State::Working && msg.contains("Activating") {
                Err(Error::ActivateFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_rollback_rolls_back_instead_of_updating() {
    let log = Log::default();
    let config = Config {
        rollback: Rollback::Previous,
        ..default_config()
    };
    run(
        &config,
        &MockRepo::default(),
        &MockNix::default(),
        &ok_ui(&log),
    )
    .expect("rollback");
    assert!(log.contains("NixOS Rollback"));
    assert!(!log.contains("Git Pull"));
}

#[test]
fn run_rollback_prints_the_diff() {
    let log = Log::default();
    let config = Config {
        rollback: Rollback::To(41),
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    run(
        &config,
        &MockRepo::default(),
        &MockNix::default(),
        &ok_ui(&log),
    )
    .expect("rollback");
    assert!(log.contains("<<< a"));
}

#[test]
fn run_rollback_propagates_the_target_error() {
    let nix = MockNix {
        rollback_target: Box::new(|_| Err(Error::RollbackFailed)),
        ..MockNix::default()
    };
    let config = Config {
        rollback: Rollback::Previous,
        ..default_config()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_rollback_propagates_the_rollback_error() {
    let nix = MockNix {
        rollback: Box::new(|_, _| Err(Error::RollbackFailed)),
        ..MockNix::default()
    };
    let config = Config {
        rollback: Rollback::Previous,
        ..default_config()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_rollback_reports_a_diff_error() {
    let config = Config {
        rollback: Rollback::Previous,
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    let nix = MockNix {
        diff_system: Box::new(|_, _| Err(Error::DiffFailed)),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_rollback_reports_a_progress_error() {
    let config = Config {
        rollback: Rollback::Previous,
        ..default_config()
    };
    assert!(run_ok(&config, &title_fails_on("NixOS Rollback")).is_err());
}

#[test]
fn run_rollback_reports_an_output_error() {
    let config = Config {
        rollback: Rollback::Previous,
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    let ui = MockUi {
        output: Box::new(|_| Err(Error::DiffFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&config, &ui).is_err());
}

#[test]
fn run_cleanup_prunes_by_age_when_configured() {
    let log = Log::default();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&calls);
    let config = Config {
        keep_since: Some(30),
        ..default_config()
    };
    let nix = MockNix {
        prune_older: Box::new(move |days| {
            seen.borrow_mut().push(days);
            Ok(())
        }),
        ..MockNix::default()
    };
    run(&config, &MockRepo::default(), &nix, &ok_ui(&log)).expect("cleanup");
    assert_eq!(*calls.borrow(), vec![30]);
}

#[test]
fn run_cleanup_keeps_by_age_with_the_default_port() {
    let config = Config {
        keep_since: Some(7),
        ..default_config()
    };
    run(
        &config,
        &MockRepo::default(),
        &MockNix::default(),
        &ok_ui(&Log::default()),
    )
    .expect("cleanup");
}

#[test]
fn run_cleanup_reports_a_prune_by_age_error() {
    let config = Config {
        keep_since: Some(30),
        ..default_config()
    };
    let nix = MockNix {
        prune_older: Box::new(|_| Err(Error::CleanupFailed)),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_reports_a_build_progress_error() {
    let ui = MockUi {
        progress: Box::new(|state, msg| {
            if state == State::Working && msg.contains("Rebuilding") {
                Err(Error::RebuildFailed)
            } else {
                Ok(())
            }
        }),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&default_config(), &ui).is_err());
}

#[test]
fn run_reports_a_diff_output_error() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    let ui = MockUi {
        output: Box::new(|_| Err(Error::DiffFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&config, &ui).is_err());
}

#[test]
fn run_only_diff_reports_an_output_error() {
    let config = Config {
        pipeline: Pipeline::Only(vec![Step::Diff]),
        ..default_config()
    };
    let ui = MockUi {
        output: Box::new(|_| Err(Error::DiffFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&config, &ui).is_err());
}

#[test]
fn run_reports_a_booted_anyway_output_error() {
    let nix = MockNix {
        activate: Box::new(|_, _| Ok(Activation::FailedButBooted)),
        ..MockNix::default()
    };
    let ui = MockUi {
        output: Box::new(|_| Err(Error::ActivateFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run(&default_config(), &MockRepo::default(), &nix, &ui).is_err());
}

#[test]
fn run_reports_a_diff_error() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    let nix = MockNix {
        diff_system: Box::new(|_, _| Err(Error::DiffFailed)),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_reports_an_activation_error() {
    let nix = MockNix {
        activate: Box::new(|_, _| Err(Error::ActivateFailed)),
        ..MockNix::default()
    };
    assert!(
        run(
            &default_config(),
            &MockRepo::default(),
            &nix,
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_only_diff_propagates_a_diff_error() {
    let config = Config {
        pipeline: Pipeline::Only(vec![Step::Diff]),
        ..default_config()
    };
    let nix = MockNix {
        diff: Box::new(|| Err(Error::DiffFailed)),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_reports_a_password_pending_error() {
    let nix = MockNix {
        password_pending: Box::new(|| Err(Error::PasswordFailed)),
        ..MockNix::default()
    };
    assert!(
        run(
            &default_config(),
            &MockRepo::default(),
            &nix,
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_reports_when_activation_failed_but_the_generation_booted() {
    let log = Log::default();
    let nix = MockNix {
        activate: Box::new(|_, _| Ok(Activation::FailedButBooted)),
        ..MockNix::default()
    };
    run(&default_config(), &MockRepo::default(), &nix, &ok_ui(&log)).expect("booted anyway");
    assert!(log.contains("bootloader anyway"));
}

#[test]
fn run_rebuild_error_propagates() {
    let nix = MockNix {
        build: Box::new(build_errs),
        ..MockNix::default()
    };
    assert!(
        run(
            &default_config(),
            &MockRepo::default(),
            &nix,
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_only_diff_without_a_hostname_succeeds() {
    let config = Config {
        hostname: None,
        pipeline: Pipeline::Only(vec![Step::Diff]),
        ..default_config()
    };
    assert!(
        run(
            &config,
            &MockRepo::default(),
            &MockNix::default(),
            &ok_ui(&Log::default())
        )
        .is_ok()
    );
}

#[test]
fn run_only_cleanup_without_a_hostname_succeeds() {
    let config = Config {
        hostname: None,
        pipeline: Pipeline::Only(vec![Step::Pull, Step::Cleanup]),
        ..default_config()
    };
    assert!(
        run(
            &config,
            &MockRepo::default(),
            &MockNix::default(),
            &ok_ui(&Log::default())
        )
        .is_ok()
    );
}

#[test]
fn run_undetected_hostname_aborts_before_pull() {
    let config = Config {
        hostname: None,
        ..default_config()
    };
    let repo = MockRepo {
        pull: Box::new(pull_errs),
        ..MockRepo::default()
    };
    let err = run(&config, &repo, &MockNix::default(), &ok_ui(&Log::default()))
        .expect_err("unknown hostname must abort");
    assert_eq!(
        std::mem::discriminant(&err),
        std::mem::discriminant(&Error::HostnameUnknown)
    );
}

#[test]
fn run_cleanup_reports_its_own_title() {
    let log = Log::default();
    assert!(run_ok(&default_config(), &ok_ui(&log)).is_ok());
    assert!(log.contains("Nix Cleanup"));
}

#[test]
fn run_cleanup_title_error_propagates() {
    assert!(run_ok(&default_config(), &title_fails_on("Nix Cleanup")).is_err());
}

#[test]
fn run_cleanup_prune_error_propagates() {
    let nix = MockNix {
        prune: Box::new(|_| Err(Error::CleanupFailed)),
        ..MockNix::default()
    };
    assert!(
        run(
            &default_config(),
            &MockRepo::default(),
            &nix,
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_cleanup_gc_error_propagates() {
    let nix = MockNix {
        gc: Box::new(|| Err(Error::CleanupFailed)),
        ..MockNix::default()
    };
    assert!(
        run(
            &default_config(),
            &MockRepo::default(),
            &nix,
            &ok_ui(&Log::default())
        )
        .is_err()
    );
}

#[test]
fn run_diff_title_error_propagates() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    assert!(run_ok(&config, &title_fails_on("Nix Diff")).is_err());
}

#[test]
fn run_diff_error_propagates() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    let nix = MockNix {
        diff: Box::new(|| Err(Error::Io(std::io::Error::other("x")))),
        ..MockNix::default()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&Log::default())).is_err());
}

#[test]
fn run_diff_output_error_propagates() {
    let config = Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },
        ..default_config()
    };
    let ui = MockUi {
        output: Box::new(|_| Err(Error::GitPullFailed)),
        ..ok_ui(&Log::default())
    };
    assert!(run_ok(&config, &ui).is_err());
}

#[test]
fn run_only_rebuild_skips_pull_and_stage() {
    let log = Log::default();
    let config = Config {
        pipeline: Pipeline::Only(vec![Step::Rebuild]),
        ..default_config()
    };
    assert!(
        run(
            &config,
            &MockRepo::default(),
            &MockNix::default(),
            &ok_ui(&log)
        )
        .is_ok()
    );
    assert!(log.contains("NixOS Rebuild"));
    assert!(!log.contains("Git Pull"));
    assert!(!log.contains("Git Changes"));
}

#[test]
fn run_only_cleanup_skips_rebuild() {
    let log = Log::default();
    let config = Config {
        pipeline: Pipeline::Only(vec![Step::Cleanup]),
        ..default_config()
    };
    assert!(
        run(
            &config,
            &MockRepo::default(),
            &MockNix::default(),
            &ok_ui(&log)
        )
        .is_ok()
    );
    assert!(!log.contains("NixOS Rebuild"));
}

#[test]
fn run_only_diff_runs_the_diff_alone() {
    let log = Log::default();
    let nix = MockNix {
        diff: Box::new(|| Ok(String::from("Version 1 -> 2\n"))),
        ..MockNix::default()
    };
    let config = Config {
        pipeline: Pipeline::Only(vec![Step::Diff]),

        ..default_config()
    };
    assert!(run(&config, &MockRepo::default(), &nix, &ok_ui(&log)).is_ok());
    assert!(log.contains("Version 1 -> 2"));
}
