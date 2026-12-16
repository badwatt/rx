use crate::domain::config::{RebuildOptions, Rollback};
use crate::domain::error::Error;

/// What the activation managed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Activation {
    /// The system switched and the generation reached the bootloader.
    Switched,
    /// Activation failed, but the generation was added to the bootloader.
    FailedButBooted,
}

/// Driven port: Nix / NixOS operations.
pub(crate) trait Nix {
    /// Update the flake inputs for `repo`.
    ///
    /// `command` replaces the default `nix flake update` when the user
    /// configured one; it runs at the repo root.
    fn update(&self, repo: &str, command: Option<&[String]>) -> Result<(), Error>;
    /// Build the system toplevel for `hostname`, returning its store path.
    fn build_system(
        &self,
        repo: &str,
        hostname: &str,
        options: &RebuildOptions,
    ) -> Result<String, Error>;
    /// Diff the running system against the built `toplevel`.
    fn diff_system(&self, toplevel: &str, full: bool) -> Result<String, Error>;
    /// Activate `toplevel`: switch now, then add it to the bootloader.
    fn activate(&self, toplevel: &str, options: &RebuildOptions) -> Result<Activation, Error>;
    /// The store path of the generation a rollback targets.
    fn rollback_target(&self, target: Rollback) -> Result<String, Error>;
    /// Point the system profile at `generation` and activate it.
    fn rollback(&self, generation: &str, options: &RebuildOptions) -> Result<(), Error>;
    /// Whether the next elevated command will ask for a sudo password.
    fn password_pending(&self) -> Result<bool, Error>;
    /// Prompt for and cache the sudo credentials now, so a later elevated
    /// command does not have to block.
    fn refresh_credentials(&self) -> Result<(), Error>;
    /// Delete old generations, keeping `keep`.
    fn prune(&self, keep: u8) -> Result<(), Error>;
    /// Delete generations older than `days`.
    fn prune_older(&self, days: u32) -> Result<(), Error>;
    /// Free unreferenced store paths.
    fn collect_garbage(&self) -> Result<(), Error>;
    /// Render the closure diff between the two newest system generations.
    ///
    /// `full` also lists the packages `dix` hides by default.
    fn diff_closures(&self, full: bool) -> Result<String, Error>;
}
