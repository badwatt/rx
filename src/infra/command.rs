use crate::domain::error::Error;

/// Adapter-internal seam: run external commands via argv.
///
/// Not a domain port — only the `git`/`nix` adapters use it, so `--dry-run`
/// can decorate a single implementation instead of every semantic port.
pub(crate) trait CommandRunner {
    /// Run a command inheriting stdio and return its exit code.
    fn run(&self, cmd: &[String]) -> Result<i32, Error>;
    /// Run a command inheriting stdio with `dir` as its working directory.
    fn run_in(&self, dir: &str, cmd: &[String]) -> Result<i32, Error>;
    /// Run a command with stderr rendered by the embedded ROM monitor,
    /// capturing stdout.
    fn capture_monitored(&self, cmd: &[String]) -> Result<(i32, String), Error>;
    /// Run a command inheriting stdio with `var=value` in its environment.
    fn run_with_env(&self, cmd: &[String], var: &str, value: &str) -> Result<i32, Error>;
    /// Run a command and capture its exit code and stdout.
    fn capture(&self, cmd: &[String]) -> Result<(i32, String), Error>;
    /// Run a command with stdout/stderr discarded, returning its exit code.
    fn probe(&self, cmd: &[String]) -> Result<i32, Error>;
    /// Whether commands are being previewed instead of executed.
    ///
    /// Steps that do their work in-process (the closure diff) cannot be
    /// previewed by echoing an argv, so they ask this instead of running.
    fn is_dry_run(&self) -> bool {
        false
    }
}
