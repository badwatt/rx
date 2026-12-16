//! Shared test utilities across modules.
//!
//! Included via main.rs & available as `crate::test_support`.

use std::io::{self, Write};

use crate::domain::error::Error;
use crate::infra::command::CommandRunner;

/// A `Write` implementation that always fails on `write` but succeeds on `flush`.
pub(crate) struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("fail"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A `Write` implementation that fails on both `write` and `flush`.
pub(crate) struct FailingFlushWriter;

impl Write for FailingFlushWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("fail"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("fail"))
    }
}

/// A `Write` implementation where `write` succeeds but `flush` fails.
pub(crate) struct FlushFailingWriter;

impl Write for FlushFailingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("fail"))
    }
}

type RunFn = Box<dyn Fn(&[String]) -> Result<i32, Error>>;
type RunInFn = Box<dyn Fn(&str, &[String]) -> Result<i32, Error>>;
type CaptureMonitoredFn = Box<dyn Fn(&[String]) -> Result<(i32, String), Error>>;
type RunEnvFn = Box<dyn Fn(&[String], &str, &str) -> Result<i32, Error>>;
type CaptureFn = Box<dyn Fn(&[String]) -> Result<(i32, String), Error>>;
type ProbeFn = Box<dyn Fn(&[String]) -> Result<i32, Error>>;
type IsDryRunFn = Box<dyn Fn() -> bool>;

/// A [`CommandRunner`] whose operations can be overridden per test; the
/// defaults succeed.
pub(crate) struct StubRunner {
    run: RunFn,
    run_in: RunInFn,
    capture_monitored: CaptureMonitoredFn,
    run_env: RunEnvFn,
    capture: CaptureFn,
    probe: ProbeFn,
    is_dry_run: IsDryRunFn,
}

impl StubRunner {
    pub(crate) fn new() -> Self {
        Self {
            run: Box::new(no_run),
            run_in: Box::new(no_run_in),
            capture_monitored: Box::new(no_capture_monitored),
            run_env: Box::new(no_run_env),
            capture: Box::new(no_capture),
            probe: Box::new(no_probe),
            is_dry_run: Box::new(not_dry_run),
        }
    }

    pub(crate) fn with_is_dry_run(mut self, dry: bool) -> Self {
        self.is_dry_run = Box::new(move || dry);
        self
    }

    pub(crate) fn with_run(
        mut self,
        f: impl Fn(&[String]) -> Result<i32, Error> + 'static,
    ) -> Self {
        self.run = Box::new(f);
        self
    }

    pub(crate) fn with_run_in(
        mut self,
        f: impl Fn(&str, &[String]) -> Result<i32, Error> + 'static,
    ) -> Self {
        self.run_in = Box::new(f);
        self
    }

    pub(crate) fn with_capture_monitored(
        mut self,
        f: impl Fn(&[String]) -> Result<(i32, String), Error> + 'static,
    ) -> Self {
        self.capture_monitored = Box::new(f);
        self
    }

    pub(crate) fn with_run_env(
        mut self,
        f: impl Fn(&[String], &str, &str) -> Result<i32, Error> + 'static,
    ) -> Self {
        self.run_env = Box::new(f);
        self
    }

    pub(crate) fn with_capture(
        mut self,
        f: impl Fn(&[String]) -> Result<(i32, String), Error> + 'static,
    ) -> Self {
        self.capture = Box::new(f);
        self
    }

    pub(crate) fn with_probe(
        mut self,
        f: impl Fn(&[String]) -> Result<i32, Error> + 'static,
    ) -> Self {
        self.probe = Box::new(f);
        self
    }
}

impl CommandRunner for StubRunner {
    fn run(&self, cmd: &[String]) -> Result<i32, Error> {
        (self.run)(cmd)
    }
    fn run_in(&self, dir: &str, cmd: &[String]) -> Result<i32, Error> {
        (self.run_in)(dir, cmd)
    }
    fn capture_monitored(&self, cmd: &[String]) -> Result<(i32, String), Error> {
        (self.capture_monitored)(cmd)
    }
    fn run_with_env(&self, cmd: &[String], var: &str, value: &str) -> Result<i32, Error> {
        (self.run_env)(cmd, var, value)
    }
    fn capture(&self, cmd: &[String]) -> Result<(i32, String), Error> {
        (self.capture)(cmd)
    }
    fn probe(&self, cmd: &[String]) -> Result<i32, Error> {
        (self.probe)(cmd)
    }
    fn is_dry_run(&self) -> bool {
        (self.is_dry_run)()
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "stub must match the CommandRunner trait signature"
)]
fn no_run(_: &[String]) -> Result<i32, Error> {
    Ok(0)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "stub must match the CommandRunner trait signature"
)]
fn no_run_in(_: &str, _: &[String]) -> Result<i32, Error> {
    Ok(0)
}

fn not_dry_run() -> bool {
    false
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "stub must match the CommandRunner trait signature"
)]
fn no_capture_monitored(_: &[String]) -> Result<(i32, String), Error> {
    Ok((0, String::new()))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "stub must match the CommandRunner trait signature"
)]
fn no_run_env(_: &[String], _: &str, _: &str) -> Result<i32, Error> {
    Ok(0)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "stub must match the CommandRunner trait signature"
)]
fn no_capture(_: &[String]) -> Result<(i32, String), Error> {
    Ok((0, String::new()))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "stub must match the CommandRunner trait signature"
)]
fn no_probe(_: &[String]) -> Result<i32, Error> {
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_runner_defaults_succeed() {
        let runner = StubRunner::new();
        assert_eq!(runner.run(&[String::from("x")]).expect("run"), 0);
        assert_eq!(
            runner.run_in("/tmp", &[String::from("x")]).expect("run in"),
            0
        );
        assert_eq!(
            runner
                .capture_monitored(&[String::from("x")])
                .expect("capture monitored")
                .0,
            0
        );
        assert_eq!(
            runner
                .run_with_env(&[String::from("x")], "K", "v")
                .expect("run env"),
            0
        );
        assert_eq!(runner.capture(&[String::from("x")]).expect("capture").0, 0);
        assert_eq!(runner.probe(&[String::from("x")]).expect("probe"), 0);
    }
}
