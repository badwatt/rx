use crate::domain::config::{RebuildOptions, Rollback};
use crate::domain::error::Error;
use std::path::PathBuf;
use std::time::Duration;

use crate::infra::command::CommandRunner;
use crate::infra::exit::ensure_success;
use crate::infra::process::ProcessRunner;

mod argv;
mod diff;

use self::argv::{
    cmd_activation, cmd_build_toplevel, cmd_collect_garbage, cmd_link_profile, cmd_prune,
    cmd_prune_older, cmd_set_profile, cmd_systemd_run_version, cmd_update, sudo_keep_alive,
    sudo_probe, sudo_validate,
};
use crate::system_update::ports::nix::{Activation, Nix};

/// Directory holding the NixOS system generations the diff compares.
const PROFILES_DIR: &str = "/nix/var/nix/profiles";

/// Stand-in toplevel for `--dry-run`, which never builds one.
const DRY_RUN_TOPLEVEL: &str = "/nix/store/<toplevel>";

/// The file a NixOS specialisation boot leaves behind.
const BOOTED_SPECIALISATION: &str = "/etc/specialisation";

/// How often the background thread renews the cached sudo credentials.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(60);

/// Renews the sudo ticket; returns `false` once it cannot be renewed.
type RefreshFn = dyn Fn() -> bool + Send + Sync + 'static;

/// Keep the cached sudo credentials fresh in the background.
///
/// `sudo -v` extends the ticket for `timestamp_timeout` only (five minutes by
/// default), and a `nixos-rebuild -ng` build can outlast it: the activation
/// would then ask for a password that no report announces. A thread that
/// renews the ticket removes that prompt. It ends with the process.
fn spawn_keep_alive(interval: Duration, refresh: Box<RefreshFn>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while refresh() {
            std::thread::sleep(interval);
        }
    })
}

/// Renew the sudo ticket without a prompt; `false` when sudo stops obliging.
fn refresh_sudo_ticket() -> bool {
    // `.ok() == Some(0)` keeps the outcome a plain value: a `matches!` arm
    // would add a region only one of the two outcomes ever executes.
    ProcessRunner.probe(&sudo_keep_alive()).ok() == Some(0)
}

/// [`Nix`] adapter backed by the `nix` / `nixos-rebuild` CLIs.
pub(crate) struct NixCli<'a> {
    runner: &'a dyn CommandRunner,
    profiles: PathBuf,
    /// Where the running system records the specialisation it booted.
    booted: PathBuf,
}

impl<'a> NixCli<'a> {
    pub(crate) fn new(runner: &'a dyn CommandRunner) -> Self {
        Self {
            runner,
            profiles: PathBuf::from(PROFILES_DIR),
            booted: PathBuf::from(BOOTED_SPECIALISATION),
        }
    }

    /// Diff the `system-<n>-link` generations found in `profiles`.
    #[cfg(test)]
    fn with_profiles(runner: &'a dyn CommandRunner, profiles: PathBuf) -> Self {
        Self {
            runner,
            profiles,
            booted: PathBuf::from(BOOTED_SPECIALISATION),
        }
    }

    /// Point both the profile directory and the booted-specialisation file at
    /// fixtures, so the resolution logic is exercised without touching `/etc`.
    #[cfg(test)]
    fn with_paths(runner: &'a dyn CommandRunner, profiles: PathBuf, booted: PathBuf) -> Self {
        Self {
            runner,
            profiles,
            booted,
        }
    }

    /// The path whose `switch-to-configuration` activates: the built system, or
    /// one of its specialisations.
    ///
    /// A named specialisation that is not in the build is a user error; one
    /// recorded by the running system falls back to the base system instead.
    fn specialisation_target(
        &self,
        toplevel: &str,
        options: &RebuildOptions,
    ) -> Result<String, Error> {
        if options.no_specialisation {
            return Ok(String::from(toplevel));
        }
        let named = options.specialisation.clone();
        let Some(name) = named.clone().or_else(|| self.booted_specialisation()) else {
            return Ok(String::from(toplevel));
        };
        let target = format!("{toplevel}/specialisation/{name}");
        if std::path::Path::new(&target).is_dir() {
            return Ok(target);
        }
        if named.is_some() {
            return Err(Error::SpecialisationUnknown);
        }
        Ok(String::from(toplevel))
    }

    /// The specialisation the running system booted, if any.
    fn booted_specialisation(&self) -> Option<String> {
        let raw = std::fs::read_to_string(&self.booted).ok()?;
        let name = raw.trim();
        if name.is_empty() {
            return None;
        }
        Some(name.to_owned())
    }

    /// The `systemd-run` output flags for the installed systemd, or none when
    /// activation runs outside a transient unit.
    fn systemd_run_output(&self) -> &'static [&'static str] {
        let has_systemd = std::path::Path::new("/run/systemd/system").is_dir();
        if !has_systemd || self.runner.is_dry_run() {
            return argv::systemd_run_args(false, "");
        }
        let version = self
            .runner
            .capture(&cmd_systemd_run_version())
            .map_or_else(|_| String::new(), |(_, output)| output);
        argv::systemd_run_args(true, &version)
    }
}

impl Nix for NixCli<'_> {
    fn update(&self, repo: &str, command: Option<&[String]>) -> Result<(), Error> {
        let status = match command {
            Some(argv) => self.runner.run_in(repo, argv)?,
            None => self.runner.run(&cmd_update(repo))?,
        };
        ensure_success(status, Error::FlakeUpdateFailed)
    }

    fn build_system(
        &self,
        repo: &str,
        hostname: &str,
        options: &RebuildOptions,
    ) -> Result<String, Error> {
        let command = cmd_build_toplevel(repo, hostname, DRY_RUN_TOPLEVEL, options);
        if self.runner.is_dry_run() {
            // The preview echoes the build; there is no path to read back.
            self.runner.capture(&command)?;
            return Ok(String::from(DRY_RUN_TOPLEVEL));
        }
        let out_link = std::env::temp_dir().join(format!("rx-system-{}", std::process::id()));
        let command = cmd_build_toplevel(repo, hostname, &out_link.to_string_lossy(), options);
        let (status, stdout) = if options.rom {
            self.runner.capture_monitored(&command)?
        } else {
            self.runner.capture(&command)?
        };
        ensure_success(status, Error::RebuildFailed)?;
        first_line(&stdout).ok_or(Error::RebuildFailed)
    }

    fn diff_system(&self, toplevel: &str, full: bool) -> Result<String, Error> {
        diff::system_diff(toplevel, full)
    }

    fn activate(&self, toplevel: &str, options: &RebuildOptions) -> Result<Activation, Error> {
        let target = self.specialisation_target(toplevel, options)?;
        let switch = format!("{target}/bin/switch-to-configuration");
        if !self.runner.is_dry_run() && !std::path::Path::new(&switch).exists() {
            return Err(Error::ActivateFailed);
        }
        let output = self.systemd_run_output();
        let has_systemd = std::path::Path::new("/run/systemd/system").is_dir();
        let status = self.runner.run(&cmd_activation(
            &target,
            "test",
            options,
            output,
            has_systemd,
        ))?;
        let activated = status == 0;
        if !activated && !options.continue_on_activation_failure {
            return Err(Error::ActivateFailed);
        }
        let profile = self.runner.run(&cmd_set_profile(toplevel))?;
        ensure_success(profile, Error::ActivateFailed)?;
        let boot = self.runner.run(&cmd_activation(
            &target,
            "boot",
            options,
            output,
            has_systemd,
        ))?;
        ensure_success(boot, Error::ActivateFailed)?;
        Ok(if activated {
            Activation::Switched
        } else {
            Activation::FailedButBooted
        })
    }

    fn rollback_target(&self, target: Rollback) -> Result<String, Error> {
        diff::rollback_target(&self.profiles, target)
    }

    fn rollback(&self, generation: &str, options: &RebuildOptions) -> Result<(), Error> {
        let previous = std::fs::read_link(self.profiles.join("system"))
            .map(|link| self.profiles.join(link))
            .ok();
        let status = self.runner.run(&cmd_link_profile(generation))?;
        ensure_success(status, Error::RollbackFailed)?;
        let output = self.systemd_run_output();
        let has_systemd = std::path::Path::new("/run/systemd/system").is_dir();
        let activated = match self.runner.run(&cmd_activation(
            generation,
            "switch",
            options,
            output,
            has_systemd,
        )) {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                self.restore_profile(previous.as_deref());
                return Err(error);
            }
        };
        if !activated {
            self.restore_profile(previous.as_deref());
            return Err(Error::RollbackFailed);
        }
        Ok(())
    }

    fn password_pending(&self) -> Result<bool, Error> {
        // `sudo -n true` only succeeds when no password is needed; any other
        // outcome means a prompt is coming.
        Ok(!matches!(self.runner.probe(&sudo_probe()), Ok(0)))
    }

    fn refresh_credentials(&self) -> Result<(), Error> {
        let status = self.runner.run(&sudo_validate())?;
        ensure_success(status, Error::PasswordFailed)?;
        // Detached on purpose: the ticket must stay fresh while the elevated
        // command runs, and the thread dies with the process.
        let _ = spawn_keep_alive(KEEP_ALIVE_INTERVAL, Box::new(refresh_sudo_ticket));
        Ok(())
    }

    fn prune(&self, keep: u8) -> Result<(), Error> {
        let status = self.runner.run(&cmd_prune(keep))?;
        ensure_success(status, Error::CleanupFailed)
    }

    fn prune_older(&self, days: u32) -> Result<(), Error> {
        let status = self.runner.run(&cmd_prune_older(days))?;
        ensure_success(status, Error::CleanupFailed)
    }

    fn collect_garbage(&self) -> Result<(), Error> {
        let status = self.runner.run(&cmd_collect_garbage())?;
        ensure_success(status, Error::CleanupFailed)
    }

    fn diff_closures(&self, full: bool) -> Result<String, Error> {
        if self.runner.is_dry_run() {
            // The diff runs in-process, so there is no argv to echo.
            let mode = if full { "--diff=full" } else { "--diff" };
            return Ok(format!(
                "$ dix diff {mode} (two newest generations in {PROFILES_DIR})"
            ));
        }
        diff::closure_diff(&self.profiles, full)
    }
}

/// Put the system profile back when a rollback failed to activate.
impl NixCli<'_> {
    fn restore_profile(&self, previous: Option<&std::path::Path>) {
        let Some(previous) = previous else {
            return;
        };
        // Best effort: the activation error is the one worth reporting.
        let _ = self
            .runner
            .run(&cmd_link_profile(&previous.to_string_lossy()));
    }
}

/// The first non-empty line of `output`, trimmed.
fn first_line(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}
