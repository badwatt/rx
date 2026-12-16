use std::fmt;

use crate::domain::error::Error;
pub(crate) use crate::domain::step::Step;

/// Default dotfiles repository path (before `~` expansion).
pub(crate) const DEFAULT_REPO: &str = "~/.dotfiles";
/// Default number of generations to keep during cleanup.
pub(crate) const DEFAULT_KEEP: u8 = 10;

/// Which generation a rollback targets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Rollback {
    /// No rollback: the normal update pipeline runs.
    #[default]
    No,
    /// The generation before the selected one.
    Previous,
    /// A specific generation number (`--rollback-to`).
    To(u64),
}

/// Behaviour switches for one rebuild.
///
/// A parsed record of flags, not a value type: one field per knob.
#[expect(
    clippy::struct_excessive_bools,
    reason = "RebuildOptions is the parsed CLI record: one field per flag"
)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RebuildOptions {
    /// `--max-jobs` value.
    pub(crate) jobs: Option<u16>,
    /// `--cores` value.
    pub(crate) cores: Option<u16>,
    /// Render the build log with the embedded ROM monitor.
    pub(crate) rom: bool,
    /// Show the closure diff between the built and the running system.
    pub(crate) diff: bool,
    /// Show the packages that diff hides by default.
    pub(crate) diff_full: bool,
    /// Install the bootloader during the boot activation.
    pub(crate) install_bootloader: bool,
    /// Run activation inside a transient `systemd-run` unit.
    pub(crate) systemd_run: bool,
    /// Add the generation to the bootloader even when activation fails.
    pub(crate) continue_on_activation_failure: bool,
    /// `--keep-going`: keep building the other derivations after a failure.
    pub(crate) keep_going: bool,
    /// `--fallback`: build locally when substituters fail.
    pub(crate) fallback: bool,
    /// `--repair`: verify and repair store paths while building.
    pub(crate) repair: bool,
    /// `--accept-flake-config`: trust the flake's `nixConfig`.
    pub(crate) flake_config: bool,
    /// `--builders`: extra build machines.
    pub(crate) builders: Option<String>,
    /// Arguments after `--`, passed to `nix build` verbatim.
    pub(crate) extra_args: Vec<String>,
    /// `--specialisation`: activate this specialisation of the built system.
    pub(crate) specialisation: Option<String>,
    /// `--no-specialisation`: ignore the booted specialisation.
    pub(crate) no_specialisation: bool,
}

/// Which steps a run performs.
#[derive(Debug, PartialEq, Clone)]
pub(crate) enum Pipeline {
    /// The default pipeline: the flake update and the closure diff follow
    /// their own flags, everything else always runs.
    Default { update: bool, diff: bool },
    /// An explicit subset (`--only`), which wins over the flags.
    Only(Vec<Step>),
}

impl Pipeline {
    /// Whether the flake update runs.
    fn update(&self) -> bool {
        match self {
            Self::Default { update, .. } => *update,
            Self::Only(steps) => steps.contains(&Step::Flake),
        }
    }

    /// Whether the closure diff runs.
    fn diff(&self) -> bool {
        match self {
            Self::Default { diff, .. } => *diff,
            Self::Only(steps) => steps.contains(&Step::Diff),
        }
    }

    /// Whether `step` belongs to this run.
    pub(crate) fn runs(&self, step: Step) -> bool {
        match self {
            Self::Default { update, diff } => match step {
                Step::Flake => *update,
                Step::Diff => *diff,
                Step::Pull | Step::Stage | Step::Rebuild | Step::Cleanup => true,
            },
            Self::Only(steps) => steps.contains(&step),
        }
    }
}

/// Parsed CLI configuration.
///
/// One field per flag: a parsed record, not a value type.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Config is the parsed CLI record: one field per flag"
)]
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Config {
    pub(crate) repo: String,
    /// Hostname for the flake attribute, or `None` when it could not be
    /// detected and no `--hostname` was given.
    pub(crate) hostname: Option<String>,
    pub(crate) keep: u8,
    /// Assume "yes" for all confirmation prompts.
    pub(crate) yes: bool,
    /// Print commands instead of executing them.
    pub(crate) dry_run: bool,
    /// Render rebuild logs with the embedded ROM monitor.
    pub(crate) rom: bool,
    /// `--diff=full`: list the packages the diff hides by default.
    pub(crate) diff_full: bool,
    /// `--install-bootloader`: install it during the boot activation.
    pub(crate) install_bootloader: bool,
    /// `--no-systemd-run`: activate without a transient systemd unit.
    pub(crate) no_systemd_run: bool,
    /// `--continue-on-activation-failure`: still add the generation.
    pub(crate) continue_on_activation_failure: bool,
    /// `--keep-going`: keep building after a failed derivation.
    pub(crate) keep_going: bool,
    /// `--fallback`: build locally when substituters fail.
    pub(crate) fallback: bool,
    /// `--repair`: verify and repair store paths while building.
    pub(crate) repair: bool,
    /// `--accept-flake-config`: trust the flake's `nixConfig`.
    pub(crate) flake_settings: bool,
    /// `--builders`: extra build machines.
    pub(crate) builders: Option<String>,
    /// Arguments after `--`, passed to `nix build` verbatim.
    pub(crate) extra_args: Vec<String>,
    /// `--specialisation`: activate this specialisation of the built system.
    pub(crate) specialisation: Option<String>,
    /// `--no-specialisation`: ignore the booted specialisation.
    pub(crate) no_specialisation: bool,
    /// `--keep-since`: delete generations older than this many days.
    pub(crate) keep_since: Option<u32>,
    /// `--rollback` / `--rollback-to`: switch back to another generation
    /// instead of running the update pipeline.
    pub(crate) rollback: Rollback,
    /// `--max-jobs` cap for the rebuild.
    pub(crate) jobs: Option<u16>,
    /// `--cores` cap for the rebuild.
    pub(crate) cores: Option<u16>,
    /// Command that replaces `nix flake update`, run at the repo root.
    pub(crate) update_command: Option<Vec<String>>,
    /// Which steps this run performs.
    pub(crate) pipeline: Pipeline,
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Config {{ repo: {}, hostname: {}, keep: {}, update: {}, diff: {} }}",
            self.repo,
            self.hostname.as_deref().unwrap_or("<not detected>"),
            self.keep,
            self.update(),
            self.diff()
        )
    }
}

impl Config {
    /// Check invariants before running the workflow.
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.repo.is_empty() {
            return Err(Error::InvalidConfig("repo path cannot be empty"));
        }
        if matches!(self.hostname.as_deref(), Some("")) {
            return Err(Error::InvalidConfig("hostname cannot be empty"));
        }
        if self.keep == 0 {
            return Err(Error::InvalidConfig("generations to keep must be > 0"));
        }
        if self.jobs == Some(0) {
            return Err(Error::InvalidConfig("jobs must be > 0"));
        }
        if self.cores == Some(0) {
            return Err(Error::InvalidConfig("cores must be > 0"));
        }
        if matches!(self.update_command.as_deref(), Some([])) {
            return Err(Error::InvalidConfig("update command cannot be empty"));
        }
        if let Rollback::To(0) = self.rollback {
            return Err(Error::InvalidConfig("generation must be > 0"));
        }
        if self.keep_since == Some(0) {
            return Err(Error::InvalidConfig(
                "generations to keep by age must be > 0",
            ));
        }
        Ok(())
    }

    /// Whether `step` belongs to this run.
    ///
    /// `--only` wins when given; otherwise pull/stage/rebuild/cleanup always run
    /// and the flake update / closure diff follow their own flags.
    pub(crate) fn runs(&self, step: Step) -> bool {
        self.pipeline.runs(step)
    }

    /// Whether the flake update runs.
    pub(crate) fn update(&self) -> bool {
        self.pipeline.update()
    }

    /// Whether the closure diff runs.
    pub(crate) fn diff(&self) -> bool {
        self.pipeline.diff()
    }

    /// The generation a rollback targets, if any.
    pub(crate) fn rollback(&self) -> Rollback {
        self.rollback
    }

    /// `--keep-since`: generations older than this many days go away.
    pub(crate) fn keep_since(&self) -> Option<u32> {
        self.keep_since
    }

    /// Whether the closure diff lists the packages it hides by default.
    pub(crate) fn diff_full(&self) -> bool {
        self.diff_full
    }

    /// The explicit `--only` list, or `None` for the default pipeline.
    pub(crate) fn only(&self) -> Option<&[Step]> {
        match &self.pipeline {
            Pipeline::Only(steps) => Some(steps),
            Pipeline::Default { .. } => None,
        }
    }

    /// `--update`: only meaningful in the default pipeline.
    pub(crate) fn set_update(&mut self, on: bool) {
        if let Pipeline::Default { update, .. } = &mut self.pipeline {
            *update = on;
        }
    }

    /// `--diff`: only meaningful in the default pipeline.
    pub(crate) fn set_diff(&mut self, on: bool) {
        if let Pipeline::Default { diff, .. } = &mut self.pipeline {
            *diff = on;
        }
    }

    /// `--diff=full`: show the packages the diff hides by default.
    pub(crate) fn set_diff_full(&mut self, on: bool) {
        self.diff_full = on;
    }

    /// `--update-command`: replace `nix flake update`.
    pub(crate) fn set_update_command(&mut self, argv: Vec<String>) {
        self.update_command = Some(argv);
    }

    /// `--only`: an explicit list wins over the flags.
    pub(crate) fn set_only(&mut self, steps: Vec<Step>) {
        self.pipeline = Pipeline::Only(steps);
    }

    /// Parallelism caps for the rebuild step.
    pub(crate) fn rebuild_options(&self) -> RebuildOptions {
        RebuildOptions {
            jobs: self.jobs,
            cores: self.cores,
            rom: self.rom,
            diff: self.diff(),
            diff_full: self.diff_full,
            install_bootloader: self.install_bootloader,
            systemd_run: !self.no_systemd_run,
            continue_on_activation_failure: self.continue_on_activation_failure,
            keep_going: self.keep_going,
            fallback: self.fallback,
            repair: self.repair,
            flake_config: self.flake_settings,
            builders: self.builders.clone(),
            extra_args: self.extra_args.clone(),
            specialisation: self.specialisation.clone(),
            no_specialisation: self.no_specialisation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Config {
        Config {
            pipeline: Pipeline::Default {
                update: true,
                diff: false,
            },
            repo: String::from("repo"),
            hostname: Some(String::from("host")),
            keep: 5,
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

    #[test]
    fn config_display_contains_repo() {
        assert!(sample().to_string().contains("repo"));
    }

    #[test]
    fn config_display_full_format() {
        assert_eq!(
            sample().to_string(),
            "Config { repo: repo, hostname: host, keep: 5, update: true, diff: false }"
        );
    }

    #[test]
    fn validate_accepts_valid_config() {
        assert!(sample().validate().is_ok());
    }

    #[test]
    fn validate_rejects_empty_repo() {
        let config = Config {
            repo: String::new(),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("empty repo").to_string(),
            "repo path cannot be empty"
        );
    }

    #[test]
    fn validate_rejects_zero_keep() {
        let config = Config {
            keep: 0,
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("zero keep").to_string(),
            "generations to keep must be > 0"
        );
    }

    #[test]
    fn validate_rejects_empty_hostname() {
        let config = Config {
            hostname: Some(String::new()),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("empty hostname").to_string(),
            "hostname cannot be empty"
        );
    }

    #[test]
    fn validate_accepts_undetected_hostname() {
        assert!(
            Config {
                hostname: None,
                ..sample()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn config_display_marks_an_undetected_hostname() {
        let config = Config {
            hostname: None,
            ..sample()
        };
        assert!(config.to_string().contains("<not detected>"));
    }

    #[test]
    fn validate_rejects_zero_jobs() {
        let config = Config {
            jobs: Some(0),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("zero jobs").to_string(),
            "jobs must be > 0"
        );
    }

    #[test]
    fn validate_rejects_generation_zero_on_a_rollback() {
        let config = Config {
            rollback: Rollback::To(0),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("generation 0").to_string(),
            "generation must be > 0"
        );
    }

    #[test]
    fn validate_rejects_zero_days_on_a_keep_since() {
        let config = Config {
            keep_since: Some(0),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("zero days").to_string(),
            "generations to keep by age must be > 0"
        );
    }

    #[test]
    fn keep_since_defaults_to_none() {
        assert_eq!(sample().keep_since(), None);
    }

    #[test]
    fn rollback_defaults_to_none() {
        assert_eq!(sample().rollback(), Rollback::No);
    }

    #[test]
    fn validate_rejects_an_empty_update_command() {
        let config = Config {
            update_command: Some(Vec::new()),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("empty command").to_string(),
            "update command cannot be empty"
        );
    }

    #[test]
    fn validate_rejects_zero_cores() {
        let config = Config {
            cores: Some(0),
            ..sample()
        };
        assert_eq!(
            config.validate().expect_err("zero cores").to_string(),
            "cores must be > 0"
        );
    }

    #[test]
    fn runs_defaults_to_the_full_pipeline() {
        let config = sample();
        assert!(config.runs(Step::Pull));
        assert!(config.runs(Step::Stage));
        assert!(config.runs(Step::Rebuild));
        assert!(config.runs(Step::Cleanup));
        assert!(config.runs(Step::Flake));
        assert!(!config.runs(Step::Diff));
    }

    #[test]
    fn runs_prefers_an_explicit_selection() {
        let config = Config {
            pipeline: Pipeline::Only(vec![Step::Diff]),

            ..sample()
        };
        assert!(config.runs(Step::Diff));
        assert!(!config.runs(Step::Pull));
        assert!(!config.runs(Step::Flake));
    }

    #[test]
    fn step_names_round_trip() {
        for step in Step::ALL {
            assert_eq!(Step::from_name(step.name()), Some(step));
        }
        assert!(Step::from_name("bogus").is_none());
        assert_eq!(Step::from_name("update"), Some(Step::Flake));
        assert_eq!(Step::names(), "pull,flake,stage,rebuild,cleanup,diff");
    }

    #[test]
    fn rebuild_options_mirror_the_config() {
        let config = Config {
            jobs: Some(2),
            cores: Some(4),
            install_bootloader: true,
            no_systemd_run: true,
            continue_on_activation_failure: true,
            ..sample()
        };
        let options = config.rebuild_options();
        assert_eq!(options.jobs, Some(2));
        assert_eq!(options.cores, Some(4));
        assert_eq!(options.rom, config.rom);
        assert_eq!(options.diff, config.diff());
        assert!(options.install_bootloader);
        assert!(!options.systemd_run);
        assert!(options.continue_on_activation_failure);
    }
}
