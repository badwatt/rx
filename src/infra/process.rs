use std::io::{self, Read, Write};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use signal_hook::consts::signal::SIGINT;
use signal_hook::flag;

use crate::domain::error::Error;
use crate::infra::command::CommandRunner;
use crate::infra::exit::exit_code;

const MONITOR_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Return the program name, or an error when `cmd` is empty.
fn program(cmd: &[String]) -> Result<&str, Error> {
    cmd.first().map(String::as_str).ok_or_else(|| {
        Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "empty command",
        ))
    })
}

/// Production [`CommandRunner`] backed by `std::process`.
pub(crate) struct ProcessRunner;

impl CommandRunner for ProcessRunner {
    fn run(&self, cmd: &[String]) -> Result<i32, Error> {
        run_cmd(cmd)
    }

    fn run_in(&self, dir: &str, cmd: &[String]) -> Result<i32, Error> {
        run_cmd_in(dir, cmd)
    }

    fn run_monitored(&self, cmd: &[String]) -> Result<i32, Error> {
        run_monitored_cmd(cmd)
    }

    fn run_with_env(&self, cmd: &[String], var: &str, value: &str) -> Result<i32, Error> {
        run_cmd_env(cmd, var, value)
    }

    fn capture(&self, cmd: &[String]) -> Result<(i32, String), Error> {
        capture_cmd(cmd)
    }

    fn probe(&self, cmd: &[String]) -> Result<i32, Error> {
        probe_cmd(cmd)
    }
}

/// Run a command via argv list (stdio inherited) and return its exit code.
///
/// A process killed by a signal returns `1`.
pub(crate) fn run_cmd(cmd: &[String]) -> Result<i32, Error> {
    run_impl(cmd, None, None)
}

/// Run a command via argv list with `dir` as its working directory.
pub(crate) fn run_cmd_in(dir: &str, cmd: &[String]) -> Result<i32, Error> {
    run_impl(cmd, Some(dir), None)
}

/// Run a command via argv list with `var=value` in its environment.
pub(crate) fn run_cmd_env(cmd: &[String], var: &str, value: &str) -> Result<i32, Error> {
    run_impl(cmd, None, Some((var, value)))
}

/// Shared body of [`run_cmd`], [`run_cmd_in`] and [`run_cmd_env`].
fn run_impl(cmd: &[String], dir: Option<&str>, env: Option<(&str, &str)>) -> Result<i32, Error> {
    let mut command = Command::new(program(cmd)?);
    command
        .args(&cmd[1..])
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    if let Some((var, value)) = env {
        command.env(var, value);
    }
    let status = command.status().map_err(Error::Io)?;
    Ok(exit_code(status))
}

/// Run `cmd` with stderr parsed by ROM while stdin/stdout remain inherited.
/// The child's exit status, not ROM's, controls the workflow result.
pub(crate) fn run_monitored_cmd(cmd: &[String]) -> Result<i32, Error> {
    let live = rom::terminal::is_live();
    let mut register_interrupt = InterruptSignal::register;
    run_monitored_cmd_with_signal_setup(cmd, live, &mut register_interrupt)
}

fn run_monitored_cmd_with_signal_setup(
    cmd: &[String],
    live: bool,
    register_interrupt: &mut dyn FnMut() -> io::Result<InterruptSignal>,
) -> Result<i32, Error> {
    let mut signals = if live {
        Some(register_interrupt().map_err(Error::Io)?)
    } else {
        None
    };
    let mut child = Command::new(program(cmd)?)
        .args(&cmd[1..])
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Error::Io)?;
    let stderr = child
        .stderr
        .take()
        .expect("the child stderr is piped above");
    let output = io::stderr();
    let mut output = output.lock();
    if let Some(signals) = signals.as_mut() {
        return run_live_monitored_child(&mut child, Box::new(stderr), &mut output, signals);
    }
    let mut stderr = io::BufReader::new(stderr);
    let monitor_failed = rom::Monitor::new(rom::Config::default(), &mut output)
        .process_stream(&mut stderr)
        .is_err();
    let mut wait = || child.wait();
    finish_monitored(monitor_failed, &mut stderr, &mut output, &mut wait)
}

struct InterruptSignal {
    signal: i32,
    received: Arc<AtomicBool>,
    default_armed: Arc<AtomicBool>,
}

struct InterruptRegistrationState {
    received: Arc<AtomicBool>,
    default_armed: Arc<AtomicBool>,
}

type SignalRegistrar = dyn FnMut(i32, Arc<AtomicBool>) -> io::Result<()>;

// Signal-hook registrations are process-global; keep one callback pair and toggle its state.
static INTERRUPT_STATE: OnceLock<Result<InterruptRegistrationState, Arc<io::Error>>> =
    OnceLock::new();

fn register_interrupt_callbacks(
    signal: i32,
    default_armed: Arc<AtomicBool>,
    received: Arc<AtomicBool>,
    register_default: &mut SignalRegistrar,
    register_flag: &mut SignalRegistrar,
) -> io::Result<()> {
    register_default(signal, default_armed)?;
    register_flag(signal, received)
}

fn clone_interrupt_registration_state(
    state: &Result<InterruptRegistrationState, Arc<io::Error>>,
) -> io::Result<InterruptRegistrationState> {
    match state {
        Ok(state) => Ok(InterruptRegistrationState {
            received: Arc::clone(&state.received),
            default_armed: Arc::clone(&state.default_armed),
        }),
        Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
    }
}

fn interrupt_registration_state() -> io::Result<InterruptRegistrationState> {
    clone_interrupt_registration_state(INTERRUPT_STATE.get_or_init(|| {
        let state = InterruptRegistrationState {
            received: Arc::new(AtomicBool::new(false)),
            default_armed: Arc::new(AtomicBool::new(true)),
        };
        let mut register_default =
            |signal, flag| flag::register_conditional_default(signal, flag).map(|_| ());
        let mut register_flag = |signal, flag| flag::register(signal, flag).map(|_| ());
        register_interrupt_callbacks(
            SIGINT,
            Arc::clone(&state.default_armed),
            Arc::clone(&state.received),
            &mut register_default,
            &mut register_flag,
        )
        .map(|()| state)
        .map_err(Arc::new)
    }))
}

fn activate_interrupt_signal(
    state: io::Result<InterruptRegistrationState>,
) -> io::Result<InterruptSignal> {
    let state = state?;
    state.received.store(false, Ordering::SeqCst);
    state.default_armed.store(false, Ordering::SeqCst);
    Ok(InterruptSignal {
        signal: SIGINT,
        received: state.received,
        default_armed: state.default_armed,
    })
}

impl InterruptSignal {
    fn register() -> io::Result<Self> {
        activate_interrupt_signal(interrupt_registration_state())
    }

    fn received(&self) -> Option<i32> {
        self.received.load(Ordering::SeqCst).then_some(self.signal)
    }

    #[cfg(test)]
    fn from_flag(signal: i32, received: Arc<AtomicBool>) -> Self {
        Self {
            signal,
            received,
            default_armed: Arc::new(AtomicBool::new(false)),
        }
    }

    fn arm_default(&self) {
        self.default_armed.store(true, Ordering::SeqCst);
    }

    fn deactivate(&self) -> Option<i32> {
        self.arm_default();
        self.received()
    }
}

impl Drop for InterruptSignal {
    fn drop(&mut self) {
        self.arm_default();
    }
}

fn run_live_monitored_child(
    child: &mut std::process::Child,
    stderr: Box<dyn Read + Send>,
    output: &mut dyn Write,
    interrupt: &InterruptSignal,
) -> Result<i32, Error> {
    let mut poll_child = || child.try_wait();
    run_live_monitored_child_with_poll(stderr, output, interrupt, &mut poll_child)
}

fn run_live_monitored_child_with_poll(
    stderr: Box<dyn Read + Send>,
    output: &mut dyn Write,
    interrupt: &InterruptSignal,
    poll_child: &mut dyn FnMut() -> io::Result<Option<ExitStatus>>,
) -> Result<i32, Error> {
    let chunks = read_chunks(stderr);
    let outcome = run_live_monitor(&chunks, output, poll_child, interrupt)?;
    // ROM is best-effort; the child's exit status controls the workflow.
    let _ = outcome.failed;
    let status = outcome.child_status;
    match outcome.interrupted_by {
        Some(signal) => Ok(128 + signal),
        None => Ok(exit_code(status)),
    }
}

fn read_chunks(mut input: Box<dyn Read + Send>) -> Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || forward_chunks(input.as_mut(), &sender));
    receiver
}

fn forward_chunks(input: &mut dyn Read, sender: &mpsc::Sender<io::Result<Vec<u8>>>) {
    let mut buffer = [0; 8192];
    loop {
        match input.read(&mut buffer) {
            Ok(0) => break,
            Ok(size) => {
                if sender.send(Ok(buffer[..size].to_vec())).is_err() {
                    break;
                }
            }
            Err(error) => {
                let _ = sender.send(Err(error));
                break;
            }
        }
    }
}

#[cfg(test)]
fn send_output(sender: &mpsc::Sender<Vec<u8>>, bytes: &[u8]) -> bool {
    sender.send(bytes.to_vec()).is_ok()
}

#[cfg(test)]
fn read_output(input: &mut dyn Read, sender: &mpsc::Sender<Vec<u8>>) {
    let mut buffer = [0; 1024];
    loop {
        match input.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(size) => {
                if !send_output(sender, &buffer[..size]) {
                    break;
                }
            }
        }
    }
}

fn render_failed(result: &io::Result<bool>) -> bool {
    result.is_err()
}

fn record_io_failure(result: &io::Result<()>, failed: &mut bool) {
    *failed |= result.is_err();
}

fn disable_live_terminal(
    terminal: &mut rom::terminal::LiveTerminal<&mut dyn Write>,
    failed: &mut bool,
) {
    *failed = true;
    let _ = terminal.retire();
}

fn handle_render_result(
    failed_render: bool,
    terminal: &mut rom::terminal::LiveTerminal<&mut dyn Write>,
    failed: &mut bool,
) {
    if failed_render {
        disable_live_terminal(terminal, failed);
    }
}

struct LiveMonitorOutcome {
    failed: bool,
    interrupted_by: Option<i32>,
    child_status: ExitStatus,
}

struct LiveRenderer<'a> {
    start: Instant,
    stream: rom::StreamEngine,
    terminal: rom::terminal::LiveTerminal<&'a mut dyn Write>,
    render: rom::RenderConfig,
    failed: bool,
}

impl<'a> LiveRenderer<'a> {
    fn new(output: &'a mut dyn Write) -> Self {
        let config = rom::Config::default();
        let mut render = config.render;
        render.ansi = true;
        let mut stream = rom::StreamEngine::new(config.engine);
        stream
            .engine_mut()
            .set_resolver(rom::FilesystemResolver::default());
        let mut terminal = rom::terminal::LiveTerminal::new(output);
        let mut failed = terminal
            .render(stream.engine().state(), &render, 0.0, false)
            .is_err();
        if failed {
            disable_live_terminal(&mut terminal, &mut failed);
        }
        Self {
            start: Instant::now(),
            stream,
            terminal,
            render,
            failed,
        }
    }

    fn is_retired(&self) -> bool {
        self.terminal.is_retired()
    }

    fn retire(&mut self) {
        disable_live_terminal(&mut self.terminal, &mut self.failed);
    }

    fn process_bytes(&mut self, bytes: &[u8]) {
        if self.is_retired() {
            let _ = self.terminal.write_passthrough(bytes);
            return;
        }
        let time = self.start.elapsed().as_secs_f64();
        if let Ok(processed) = self.stream.push_at(bytes, time) {
            if write_rom_output(processed.output, &mut self.terminal, &self.render).is_err()
                || render_failed(&self.terminal.render(
                    self.stream.engine().state(),
                    &self.render,
                    time,
                    false,
                ))
            {
                self.retire();
            }
        } else {
            self.retire();
            let _ = self.terminal.write_passthrough(bytes);
        }
    }

    fn tick(&mut self) {
        if self.is_retired() {
            return;
        }
        let time = self.start.elapsed().as_secs_f64();
        let engine = self.stream.engine_mut();
        engine.poll_lookups(time);
        engine.sample_usage(time);
        let result = self
            .terminal
            .render(self.stream.engine().state(), &self.render, time, false);
        handle_render_result(render_failed(&result), &mut self.terminal, &mut self.failed);
    }

    fn finish_frame(&mut self, time: f64, result: &io::Result<bool>) {
        match result {
            Ok(true) => self.failed |= self.terminal.finish().is_err(),
            Ok(false) => {
                record_io_failure(
                    &self
                        .terminal
                        .append_final(self.stream.engine().state(), &self.render, time),
                    &mut self.failed,
                );
            }
            Err(_) => self.failed = true,
        }
    }

    fn finish(&mut self, retire_graph: bool) {
        let time = self.start.elapsed().as_secs_f64();
        if retire_graph {
            match self.stream.finish_at(time) {
                Ok(finished) => {
                    record_io_failure(
                        &write_rom_output(finished.output, &mut self.terminal, &self.render),
                        &mut self.failed,
                    );
                }
                Err(_) => self.failed = true,
            }
            self.failed |= self.terminal.retire().is_err();
        } else if !self.is_retired() {
            if let Ok(finished) = self.stream.finish_at(time) {
                record_io_failure(
                    &write_rom_output(finished.output, &mut self.terminal, &self.render),
                    &mut self.failed,
                );
                let result =
                    self.terminal
                        .render(self.stream.engine().state(), &self.render, time, true);
                self.finish_frame(time, &result);
            } else {
                self.failed = true;
                let _ = self.terminal.retire();
            }
        }
    }
}

/// Renders ROM's live dashboard until both stderr is drained and the child exits.
fn run_live_monitor(
    input: &Receiver<io::Result<Vec<u8>>>,
    output: &mut dyn Write,
    poll_child: &mut dyn FnMut() -> io::Result<Option<ExitStatus>>,
    interrupt: &InterruptSignal,
) -> Result<LiveMonitorOutcome, Error> {
    let mut renderer = LiveRenderer::new(output);
    let mut interrupted_by = None;
    let mut child_status = None;
    let mut stream_ended = false;
    let child_status = loop {
        if interrupted_by.is_none()
            && let Some(signal) = interrupt.received()
        {
            interrupted_by = Some(signal);
            renderer.retire();
        }
        if child_status.is_none() {
            child_status = poll_child().map_err(Error::Io)?;
        }
        if stream_ended {
            if let Some(status) = child_status {
                break status;
            }
            std::thread::sleep(MONITOR_POLL_INTERVAL);
            continue;
        }
        match input.recv_timeout(MONITOR_POLL_INTERVAL) {
            Ok(Ok(bytes)) => renderer.process_bytes(&bytes),
            Ok(Err(_)) => renderer.retire(),
            Err(mpsc::RecvTimeoutError::Timeout) => renderer.tick(),
            Err(mpsc::RecvTimeoutError::Disconnected) => stream_ended = true,
        }
    };
    let signal_during_teardown = interrupt.deactivate();
    if interrupted_by.is_none() {
        interrupted_by = signal_during_teardown;
    }
    renderer.finish(interrupted_by.is_some() || !child_status.success());
    Ok(LiveMonitorOutcome {
        failed: renderer.failed
            || renderer.stream.engine().state().has_errors()
            || renderer.stream.engine().state().has_unfinished(),
        interrupted_by,
        child_status,
    })
}

fn write_rom_output(
    output: Vec<rom::Output>,
    writer: &mut dyn Write,
    render: &rom::RenderConfig,
) -> io::Result<()> {
    for item in output {
        match item {
            rom::Output::Passthrough(bytes) => writer.write_all(&bytes)?,
            rom::Output::Log(line) => {
                writeln!(writer, "{}", rom::display::format_log(&line, render))?;
            }
        }
    }
    Ok(())
}

fn finish_monitored(
    monitor_failed: bool,
    stderr: &mut dyn io::Read,
    output: &mut dyn io::Write,
    wait: &mut dyn FnMut() -> io::Result<std::process::ExitStatus>,
) -> Result<i32, Error> {
    if monitor_failed {
        // ROM may stop parsing early on malformed input. Drain the pipe so the
        // rebuild cannot block on a full stderr pipe while we wait for it.
        io::copy(stderr, output).map_err(Error::Io)?;
    }
    wait_exit_code(wait)
}

fn wait_exit_code(
    wait: &mut dyn FnMut() -> io::Result<std::process::ExitStatus>,
) -> Result<i32, Error> {
    wait().map(exit_code).map_err(Error::Io)
}

/// Run a command via argv list and return its exit code and lossy-UTF-8 stdout.
///
/// stderr is inherited so diagnostics stay visible.
pub(crate) fn capture_cmd(cmd: &[String]) -> Result<(i32, String), Error> {
    let output = Command::new(program(cmd)?)
        .args(&cmd[1..])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(Error::Io)?;
    Ok((
        exit_code(output.status),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// Run a command via argv list with stdout/stderr discarded, returning its
/// exit code. Used for capability probes that must stay silent.
pub(crate) fn probe_cmd(cmd: &[String]) -> Result<i32, Error> {
    let status = Command::new(program(cmd)?)
        .args(&cmd[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(Error::Io)?;
    Ok(exit_code(status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FailingWriter;

    fn wait_error() -> io::Result<std::process::ExitStatus> {
        Err(io::Error::other("wait"))
    }

    #[test]
    fn finish_monitored_propagates_stderr_write_error() {
        let mut input = io::Cursor::new(b"diagnostic");
        let mut wait = wait_error;
        assert!(finish_monitored(true, &mut input, &mut FailingWriter, &mut wait).is_err());
    }

    #[test]
    fn finish_monitored_propagates_wait_error() {
        let mut input = io::Cursor::new(b"");
        let mut wait = wait_error;
        assert!(finish_monitored(false, &mut input, &mut Vec::new(), &mut wait).is_err());
    }

    #[test]
    fn run_cmd_true_returns_zero() {
        assert_eq!(run_cmd(&["true".into()]).expect("run true"), 0);
    }

    #[test]
    fn run_cmd_false_returns_one() {
        assert_eq!(run_cmd(&["false".into()]).expect("run false"), 1);
    }

    #[test]
    fn run_cmd_in_uses_the_working_directory() {
        let cmd = vec!["sh".into(), "-c".into(), "test \"$(pwd)\" = /".into()];
        assert_eq!(run_cmd_in("/", &cmd).expect("run in root"), 0);
    }

    #[test]
    fn run_cmd_in_missing_directory_returns_io_error() {
        let cmd = vec!["true".into()];
        assert!(run_cmd_in("/nonexistent_rx_dir_xyz", &cmd).is_err());
    }

    #[test]
    fn process_runner_run_in_returns_zero() {
        assert_eq!(
            ProcessRunner.run_in("/", &["true".into()]).expect("run in"),
            0
        );
    }

    #[test]
    fn run_cmd_not_found_returns_io_error() {
        let result = run_cmd(&["nonexistent_cmd_zxy123".into()]);
        assert!(result.is_err());
        let err = result.expect_err("expected io err");
        assert_eq!(
            std::mem::discriminant(&err),
            std::mem::discriminant(&Error::Io(std::io::Error::other("")))
        );
    }

    #[test]
    fn run_cmd_signal_returns_signal_code() {
        let result = run_cmd(&["sh".into(), "-c".into(), "kill -9 $$".into()]);
        assert!(result.is_ok());
        assert_eq!(result.expect("run cmd signal"), 137);
    }

    #[cfg(target_os = "linux")]
    fn shell_quote(value: &str) -> String {
        format!("'{}'", value.replace('\'', "'\\''"))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn run_monitored_renders_rom_dashboard_on_a_tty() {
        if let Some(mode) = std::env::var_os("RX_ROM_PTY_CHILD") {
            run_rom_child(mode.to_string_lossy().as_ref());
            return;
        }
        let executable = std::env::current_exe().expect("test executable");
        for (mode, cols, rows) in [
            ("valid", "100", "30"),
            ("failed", "100", "30"),
            ("post-monitor-control", "100", "30"),
            ("invalid", "100", "30"),
            ("unfinished", "100", "30"),
            ("malformed-tail", "100", "30"),
            ("partial", "100", "30"),
            ("active", "100", "30"),
            ("narrow", "10", "4"),
            ("io-initial", "100", "30"),
            ("io-read", "100", "30"),
            ("io-parse-retire", "100", "30"),
            ("io-parse-write", "100", "30"),
            ("io-render", "100", "30"),
            ("io-finish-record", "100", "30"),
            ("io-default", "100", "30"),
            ("io-finish-retire", "100", "30"),
            ("io-final-render", "100", "30"),
            ("io-finish", "100", "30"),
        ] {
            let transcript = run_rom_pty_case(&executable, mode, cols, rows);
            if mode == "valid" {
                assert!(transcript.contains("\u{1b}[?2026h"), "{transcript:?}");
                assert!(transcript.contains("plain passthrough"));
            } else if mode == "invalid" {
                assert!(transcript.contains("@nix invalid"));
            } else if mode == "failed" {
                let marker = transcript
                    .find("child-failed")
                    .expect("failure status marker");
                let active = transcript
                    .find("\u{f04b}\u{a0}1")
                    .expect("active ROM frame before child failure");
                let clear = transcript[..marker]
                    .rfind("\x1b[2K")
                    .expect("graph clear before failure marker");
                assert!(active < clear && clear < marker);
                assert!(!transcript[clear..marker].contains("Finished after"));
                assert!(transcript.contains("failure-diagnostic"));
            } else if mode == "partial" {
                assert!(transcript.find("partial prompt>") < transcript.find("child-done"));
            } else if mode == "active" {
                let done = transcript.find("child-done").expect("child completion");
                assert!(transcript[..done].contains("\u{f04b}\u{a0}1"));
            }
        }
        run_rom_interactive_case(&executable);
        run_rom_interrupt_case(&executable);
        run_rom_post_monitor_signal_case(&executable);
    }

    #[cfg(target_os = "linux")]
    fn post_monitor_sends_signal(mode: &str) -> bool {
        mode == "post-monitor"
    }

    #[cfg(target_os = "linux")]
    fn run_rom_post_monitor_child(
        send_signal: bool,
        raise: fn(i32) -> io::Result<()>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let status = run_monitored_cmd(&["true".into()]).expect("monitor child");
        assert_eq!(status, 0);
        output.write_all(b"monitor-returned\n")?;
        if send_signal {
            raise(SIGINT)?;
        }
        output.write_all(b"post-monitor-signal-returned\n")?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn no_raise(signal: i32) -> io::Result<()> {
        if signal == SIGINT {
            Ok(())
        } else {
            Err(io::Error::other("unexpected signal"))
        }
    }

    #[cfg(target_os = "linux")]
    fn fail_raise(signal: i32) -> io::Result<()> {
        if signal == SIGINT {
            Err(io::Error::other("signal delivery failed"))
        } else {
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    fn run_rom_child(mode: &str) {
        assert!(rom::terminal::is_live());
        if mode.starts_with("io-") {
            run_live_monitor_failure(mode);
            return;
        }
        if mode == "post-monitor" || mode == "post-monitor-control" {
            let stderr = io::stderr();
            let mut output = stderr.lock();
            run_rom_post_monitor_child(
                post_monitor_sends_signal(mode),
                signal_hook::low_level::raise,
                &mut output,
            )
            .expect("post-monitor child signal action");
            return;
        }
        if mode == "failed" {
            let command = [
                String::from("sh"),
                String::from("-c"),
                String::from(
                    r#"printf '%s\n' '@nix {"action":"start","id":10,"level":3,"parent":0,"text":"building demo","type":105,"fields":["/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv","",1,1]}' >&2; printf 'failure-diagnostic\n' >&2; exit 1"#,
                ),
            ];
            assert_eq!(run_monitored_cmd(&command).expect("failed child"), 1);
            io::stderr()
                .write_all(b"child-failed\n")
                .expect("write failure marker");
            return;
        }
        if mode == "interrupt" {
            assert_eq!(
                run_monitored_cmd(&["true".into()]).expect("first monitor"),
                0
            );
            let command = [
                String::from("sh"),
                String::from("-c"),
                String::from(
                    r#"printf '%s\n' '@nix {"action":"start","id":10,"level":3,"parent":0,"text":"building demo","type":105,"fields":["/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv","",1,1]}' >&2; sleep 30"#,
                ),
            ];
            assert_eq!(run_monitored_cmd(&command).expect("interrupted child"), 130);
            return;
        }
        let script = match mode {
            "invalid" => r"printf '%s\n' '@nix invalid' 'after invalid' >&2",
            "unfinished" | "active" => {
                r#"printf '%s\n' '@nix {"action":"start","id":10,"level":3,"parent":0,"text":"building demo","type":105,"fields":["/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv","",1,1]}' >&2"#
            }
            "malformed-tail" => "printf '%s' '@nix {\\\"action\\\":' >&2",
            "partial" => "printf 'partial prompt> ' >&2; sleep 1; printf 'child-done\\n' >&2",
            "stdin" => {
                "printf '@nix invalid\\npartial prompt> ' >&2; IFS= read -r answer; printf 'child-done\\n' >&2"
            }
            _ => {
                r#"printf '%s\n' 'plain passthrough' '@nix {"action":"msg","level":3,"msg":"from child"}' >&2"#
            }
        };
        let script = if mode == "active" {
            format!("{script}; sleep 2; printf 'child-done\\n' >&2")
        } else {
            String::from(script)
        };
        let command = [String::from("sh"), String::from("-c"), script];
        assert_eq!(run_monitored_cmd(&command).expect("run monitored child"), 0);
    }

    #[cfg(target_os = "linux")]
    fn run_rom_pty_case(
        executable: &std::path::Path,
        mode: &str,
        cols: &str,
        rows: &str,
    ) -> String {
        let command = format!(
            "stty cols {cols} rows {rows}; TERM=xterm-256color RX_ROM_PTY_CHILD={mode} {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
            shell_quote(&executable.display().to_string())
        );
        let output = Command::new("script")
            .args(["-qefc", &command, "/dev/null"])
            .output()
            .expect("run test through a pseudo-terminal");
        assert!(
            output.status.success(),
            "{mode}: stdout={}, stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    #[cfg(target_os = "linux")]
    fn run_rom_interrupt_case(executable: &std::path::Path) {
        let command = format!(
            "stty cols 100 rows 30; TERM=xterm-256color RX_ROM_PTY_CHILD=interrupt {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
            shell_quote(&executable.display().to_string())
        );
        let mut child = Command::new("script")
            .args(["-qefc", &command, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start interrupt pseudo-terminal");
        let mut child_stdin = child.stdin.take().expect("script stdin");
        let child_stdout = child.stdout.take().expect("script stdout");
        let (sender, receiver) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut child_stdout = child_stdout;
            read_output(&mut child_stdout, &sender);
        });
        let active = "\u{f04b}\u{a0}1".as_bytes();
        let mut transcript = Vec::new();
        while !transcript
            .windows(active.len())
            .any(|window| window == active)
        {
            transcript.extend(
                receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("active ROM frame before Ctrl-C"),
            );
        }
        child_stdin.write_all(b"\x03").expect("send Ctrl-C");
        drop(child_stdin);
        assert!(child.wait().expect("wait for interrupted pty").success());
        reader.join().expect("join interrupt pty reader");
        transcript.extend(receiver.try_iter().flatten());
        let transcript = String::from_utf8_lossy(&transcript);
        let interrupt = transcript.rfind("^C").expect("terminal echoed Ctrl-C");
        assert!(
            transcript[interrupt..].contains("\x1b[2K"),
            "ROM graph cleared after Ctrl-C: {transcript:?}"
        );
    }

    #[cfg(target_os = "linux")]
    fn run_rom_post_monitor_signal_case(executable: &std::path::Path) {
        let command = format!(
            "stty cols 100 rows 30; TERM=xterm-256color RX_ROM_PTY_CHILD=post-monitor {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
            shell_quote(&executable.display().to_string())
        );
        let mut child = Command::new("script")
            .args(["-qefc", &command, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start post-monitor pseudo-terminal");
        drop(child.stdin.take().expect("script stdin"));
        let child_stdout = child.stdout.take().expect("script stdout");
        let (sender, receiver) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut child_stdout = child_stdout;
            read_output(&mut child_stdout, &sender);
        });
        let mut transcript = Vec::new();
        while !transcript
            .windows(b"monitor-returned".len())
            .any(|window| window == b"monitor-returned")
        {
            transcript.extend(
                receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("monitor completion marker before second Ctrl-C"),
            );
        }
        assert_eq!(
            child.wait().expect("wait for post-monitor signal").code(),
            Some(128 + SIGINT)
        );
        reader.join().expect("join post-monitor reader");
        transcript.extend(receiver.try_iter().flatten());
        assert!(!String::from_utf8_lossy(&transcript).contains("post-monitor-signal-returned"));
    }

    #[cfg(target_os = "linux")]
    fn run_rom_interactive_case(executable: &std::path::Path) {
        let command = format!(
            "stty cols 100 rows 30; TERM=xterm-256color RX_ROM_PTY_CHILD=stdin {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
            shell_quote(&executable.display().to_string())
        );
        let mut child = Command::new("script")
            .args(["-qefc", &command, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start interactive pseudo-terminal");
        let mut child_stdin = child.stdin.take().expect("script stdin");
        let child_stdout = child.stdout.take().expect("script stdout");
        let (sender, receiver) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut child_stdout = child_stdout;
            read_output(&mut child_stdout, &sender);
        });
        let mut transcript = Vec::new();
        while !transcript
            .windows(b"partial prompt> ".len())
            .any(|window| window == b"partial prompt> ")
        {
            transcript.extend(
                receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("partial stderr visible while child waits for stdin"),
            );
        }
        assert!(matches!(
            receiver.recv_timeout(Duration::from_millis(250)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        drop(receiver);
        child_stdin
            .write_all(b"continue\n")
            .expect("answer child prompt");
        drop(child_stdin);
        assert!(child.wait().expect("wait for interactive pty").success());
        reader.join().expect("join pty reader");
    }

    struct FailingAfter {
        writes: usize,
        fail_on: usize,
    }

    impl Write for FailingAfter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            if self.writes == self.fail_on {
                Err(io::Error::other("injected write failure"))
            } else {
                Ok(bytes.len())
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailingReader;

    impl io::Read for FailingReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("injected read failure"))
        }
    }

    fn poll_success_status() -> io::Result<Option<ExitStatus>> {
        Command::new("true").status().map(Some)
    }

    fn no_interrupt() -> InterruptSignal {
        InterruptSignal::from_flag(SIGINT, Arc::new(AtomicBool::new(false)))
    }

    fn run_live_monitor_failure(mode: &str) {
        if mode == "io-read" {
            let mut poll_child = poll_success_status;
            assert!(
                run_live_monitor(
                    &read_chunks(Box::new(FailingReader)),
                    &mut Vec::new(),
                    &mut poll_child,
                    &no_interrupt(),
                )
                .expect("monitor with completed child")
                .failed
            );
            return;
        }
        let input: &[u8] = match mode {
            "io-parse-retire" | "io-parse-write" => b"@nix invalid\n",
            "io-render" => b"@nix {\"action\":\"msg\",\"level\":3,\"msg\":\"from child\"}\n",
            "io-initial" => b"first chunk",
            "io-finish-retire" | "io-finish-record" => b"@nix {\"action\":",
            _ => b"",
        };
        let fail_on = match mode {
            "io-initial" => 1,
            "io-parse-retire" | "io-render" | "io-finish-retire" | "io-final-render" => 2,
            "io-parse-write" | "io-finish" => 3,
            _ => 0,
        };
        let (sender, receiver) = mpsc::channel();
        if !input.is_empty() {
            sender.send(Ok(input.to_vec())).expect("send test input");
        }
        if mode == "io-initial" {
            sender
                .send(Ok(b"second chunk".to_vec()))
                .expect("send second chunk");
        }
        drop(sender);
        let mut writer = FailingAfter { writes: 0, fail_on };
        let mut poll_child = poll_success_status;
        let interrupt = no_interrupt();
        let result = run_live_monitor(&receiver, &mut writer, &mut poll_child, &interrupt)
            .expect("monitor with completed child");
        assert_eq!(
            result.failed,
            mode != "io-default",
            "{mode}: failed={}, status={:?}",
            result.failed,
            result.child_status.code()
        );
    }

    #[test]
    fn forward_chunks_stops_when_the_receiver_is_gone() {
        let (sender, receiver) = mpsc::channel();
        drop(receiver);
        forward_chunks(&mut io::Cursor::new(b"chunk"), &sender);
    }

    #[test]
    fn read_chunks_forwards_reader_errors() {
        let receiver = read_chunks(Box::new(FailingReader));
        assert!(receiver.recv().expect("reader error message").is_err());
    }

    #[test]
    fn read_output_stops_at_eof() {
        let (sender, receiver) = mpsc::channel();
        read_output(&mut io::Cursor::new(b""), &sender);
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn send_output_reports_a_disconnected_receiver() {
        let (sender, receiver) = mpsc::channel();
        drop(receiver);
        assert!(!send_output(&sender, b"chunk"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn run_rom_post_monitor_child_exercises_both_signal_paths() {
        assert!(!post_monitor_sends_signal("post-monitor-control"));
        assert!(post_monitor_sends_signal("post-monitor"));
        assert!(no_raise(0).is_err());
        assert!(fail_raise(0).is_ok());
        let mut output = Vec::new();
        assert!(run_rom_post_monitor_child(false, no_raise, &mut output).is_ok());
        assert!(run_rom_post_monitor_child(true, no_raise, &mut output).is_ok());
        assert!(run_rom_post_monitor_child(true, fail_raise, &mut output).is_err());
        let mut failing_output = FailingAfter {
            writes: 0,
            fail_on: 2,
        };
        assert!(run_rom_post_monitor_child(false, no_raise, &mut failing_output).is_err());
        let mut first_failing_output = FailingAfter {
            writes: 0,
            fail_on: 1,
        };
        assert!(run_rom_post_monitor_child(false, no_raise, &mut first_failing_output).is_err());
    }

    #[test]
    fn live_renderer_appends_a_frame_when_render_is_already_final() {
        let mut output = Vec::new();
        let mut renderer = LiveRenderer::new(&mut output);
        renderer.finish_frame(0.0, &Ok(false));
        assert!(!renderer.failed);
    }

    #[test]
    fn run_live_monitor_returns_a_child_poll_error() {
        let mut poll_child = || Err(io::Error::other("child poll failed"));
        assert!(
            run_live_monitored_child_with_poll(
                Box::new(io::empty()),
                &mut Vec::new(),
                &no_interrupt(),
                &mut poll_child,
            )
            .is_err()
        );
    }

    #[test]
    fn run_live_monitor_handles_a_completed_empty_stream() {
        run_live_monitor_failure("io-default");
    }

    #[test]
    fn run_live_monitor_waits_for_child_after_stderr_eof() {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let mut polls = 0;
        let mut poll_child = || {
            polls += 1;
            if polls < 3 {
                Ok(None)
            } else {
                poll_success_status()
            }
        };
        let interrupt = no_interrupt();
        let result = run_live_monitor(&receiver, &mut Vec::new(), &mut poll_child, &interrupt)
            .expect("wait for child after EOF");
        assert_eq!(result.child_status.code(), Some(0));
    }

    #[test]
    fn run_live_monitor_retires_when_child_fails() {
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Ok(b"@nix invalid\\n".to_vec()))
            .expect("send invalid event");
        drop(sender);
        let mut poll_child = || Command::new("false").status().map(Some);
        let interrupt = no_interrupt();
        let result = run_live_monitor(&receiver, &mut Vec::new(), &mut poll_child, &interrupt)
            .expect("monitor failed child");
        assert_eq!(result.child_status.code(), Some(1));
        assert!(result.failed);
    }

    #[test]
    fn run_live_monitor_finishes_an_incomplete_record() {
        run_live_monitor_failure("io-finish-retire");
    }

    fn register_successful(signal: i32, _: Arc<AtomicBool>) -> io::Result<()> {
        if signal == SIGINT {
            Ok(())
        } else {
            Err(io::Error::other("unexpected signal"))
        }
    }

    fn register_failed(signal: i32, _: Arc<AtomicBool>) -> io::Result<()> {
        if signal == SIGINT {
            Err(io::Error::other("registration failed"))
        } else {
            Ok(())
        }
    }

    #[test]
    fn interrupt_registration_state_clones_cached_values_and_preserves_errors() {
        let received = Arc::new(AtomicBool::new(false));
        let default_armed = Arc::new(AtomicBool::new(true));
        let cloned = clone_interrupt_registration_state(&Ok(InterruptRegistrationState {
            received: Arc::clone(&received),
            default_armed: Arc::clone(&default_armed),
        }))
        .expect("clone registration state");
        assert!(Arc::ptr_eq(&cloned.received, &received));
        assert!(
            clone_interrupt_registration_state(&Err(Arc::new(io::Error::other(
                "registration failed",
            ))))
            .is_err()
        );
    }

    #[test]
    fn interrupt_signal_activation_toggles_a_test_state_and_propagates_errors() {
        let signal = activate_interrupt_signal(Ok(InterruptRegistrationState {
            received: Arc::new(AtomicBool::new(true)),
            default_armed: Arc::new(AtomicBool::new(true)),
        }))
        .expect("activate signal state");
        assert!(!signal.received.load(Ordering::SeqCst));
        assert!(!signal.default_armed.load(Ordering::SeqCst));
        assert!(activate_interrupt_signal(Err(io::Error::other("registration failed"))).is_err());
    }

    #[test]
    fn interrupt_signal_registration_stops_after_failure() {
        let received = Arc::new(AtomicBool::new(false));
        let default_armed = Arc::new(AtomicBool::new(true));
        let mut default = register_successful;
        let mut flag = register_failed;
        assert!(
            register_interrupt_callbacks(
                SIGINT,
                Arc::clone(&default_armed),
                Arc::clone(&received),
                &mut default,
                &mut flag,
            )
            .is_err()
        );
        let mut default = register_failed;
        let mut flag = register_successful;
        assert!(
            register_interrupt_callbacks(
                SIGINT,
                Arc::clone(&default_armed),
                Arc::clone(&received),
                &mut default,
                &mut flag,
            )
            .is_err()
        );
        let mut default = register_successful;
        let mut flag = register_successful;
        assert!(
            register_interrupt_callbacks(
                SIGINT,
                Arc::clone(&default_armed),
                Arc::clone(&received),
                &mut default,
                &mut flag,
            )
            .is_ok()
        );
        assert!(register_successful(0, Arc::clone(&received)).is_err());
        assert!(register_failed(0, Arc::clone(&received)).is_ok());
    }

    #[test]
    fn record_io_failure_marks_errors_but_preserves_success() {
        let mut failed = false;
        record_io_failure(&Ok(()), &mut failed);
        assert!(!failed);
        record_io_failure(&Err(io::Error::other("write failed")), &mut failed);
        assert!(failed);
    }

    #[test]
    fn handle_render_result_disables_a_failed_terminal() {
        let mut output = Vec::new();
        let writer: &mut dyn Write = &mut output;
        let mut terminal = rom::terminal::LiveTerminal::new(writer);
        let mut failed = false;
        handle_render_result(
            render_failed(&Err(io::Error::other("render"))),
            &mut terminal,
            &mut failed,
        );
        assert!(failed && terminal.is_retired());
    }

    #[test]
    fn render_failed_distinguishes_terminal_errors() {
        assert!(!render_failed(&Ok(false)));
        assert!(render_failed(&Err(io::Error::other("render"))));
    }

    #[test]
    fn write_rom_output_formats_structured_log() {
        let output = rom::Output::Log(rom::LogLine {
            prefix: String::new(),
            styled: String::from("from build"),
            plain: String::from("from build"),
        });
        let mut writer = Vec::new();
        write_rom_output(vec![output], &mut writer, &rom::RenderConfig::default())
            .expect("write ROM output");
        assert_eq!(String::from_utf8_lossy(&writer).trim(), "from build");
    }

    #[test]
    fn write_rom_output_propagates_passthrough_write_error() {
        let output = rom::Output::Passthrough(b"prompt".to_vec());
        assert!(
            write_rom_output(
                vec![output],
                &mut FailingWriter,
                &rom::RenderConfig::default()
            )
            .is_err()
        );
    }

    #[test]
    fn write_rom_output_propagates_log_write_error() {
        let output = rom::Output::Log(rom::LogLine {
            prefix: String::new(),
            styled: String::from("from build"),
            plain: String::from("from build"),
        });
        assert!(
            write_rom_output(
                vec![output],
                &mut FailingWriter,
                &rom::RenderConfig::default()
            )
            .is_err()
        );
    }

    #[test]
    fn run_monitored_returns_signal_registration_error() {
        let mut register = || Err(io::Error::other("signal setup"));
        assert!(
            run_monitored_cmd_with_signal_setup(&["true".into()], true, &mut register).is_err()
        );
    }

    #[test]
    fn run_live_monitor_handles_signal_after_stderr_eof_before_child_exit() {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let flag = Arc::new(AtomicBool::new(false));
        let interrupt = InterruptSignal::from_flag(SIGINT, Arc::clone(&flag));
        let mut polls = 0;
        let mut poll_child = || {
            polls += 1;
            if polls == 2 {
                // The second poll follows the monitor handling the closed stderr receiver.
                flag.store(true, Ordering::SeqCst);
            }
            if polls < 3 {
                Ok(None)
            } else {
                poll_success_status()
            }
        };
        let result = run_live_monitor(&receiver, &mut Vec::new(), &mut poll_child, &interrupt)
            .expect("monitor after stderr EOF");
        assert_eq!(result.interrupted_by, Some(SIGINT));
        assert_eq!(result.child_status.code(), Some(0));
        assert!(polls >= 3);
    }

    #[test]
    fn run_monitored_keeps_the_command_status() {
        assert_eq!(
            run_monitored_cmd(&["true".into()]).expect("monitor true"),
            0
        );
        assert_eq!(
            run_monitored_cmd(&["false".into()]).expect("monitor false"),
            1
        );
    }

    #[test]
    fn run_monitored_drains_stderr_after_invalid_rom_record() {
        let cmd = vec![
            String::from("sh"),
            String::from("-c"),
            String::from("printf '@nix invalid\\n' >&2"),
        ];
        assert_eq!(run_monitored_cmd(&cmd).expect("monitor invalid record"), 0);
    }
    #[test]
    fn run_monitored_empty_command_returns_error() {
        assert!(run_monitored_cmd(&[]).is_err());
    }

    #[test]
    fn run_monitored_missing_command_returns_io_error() {
        assert!(run_monitored_cmd(&["nonexistent_cmd_zxy".into()]).is_err());
    }

    #[test]
    fn process_runner_run_monitored_returns_zero() {
        assert_eq!(
            ProcessRunner
                .run_monitored(&["true".into()])
                .expect("monitor true"),
            0
        );
    }

    #[test]
    fn run_monitored_renders_internal_json_messages() {
        let cmd = vec![
            String::from("sh"),
            String::from("-c"),
            String::from(
                "printf '%s\\n' '@nix {\"action\":\"msg\",\"level\":3,\"msg\":\"from child\"}' >&2",
            ),
        ];
        assert_eq!(run_monitored_cmd(&cmd).expect("monitor message"), 0);
    }

    #[test]
    fn capture_cmd_echo_returns_status_and_stdout() {
        let (status, out) = capture_cmd(&["echo".into(), "hello".into()]).expect("capture echo");
        assert_eq!(status, 0);
        assert_eq!(out, "hello\n");
    }

    #[test]
    fn capture_cmd_nonzero_returns_status_and_stdout() {
        let (status, out) =
            capture_cmd(&["sh".into(), "-c".into(), "echo x; exit 3".into()]).expect("capture");
        assert_eq!(status, 3);
        assert_eq!(out, "x\n");
    }

    #[test]
    fn capture_cmd_not_found_returns_io_error() {
        assert!(capture_cmd(&["nonexistent_cmd_zxy123".into()]).is_err());
    }

    #[test]
    fn run_cmd_empty_returns_error() {
        assert!(run_cmd(&[]).is_err());
    }

    #[test]
    fn capture_cmd_empty_returns_error() {
        assert!(capture_cmd(&[]).is_err());
    }

    #[test]
    fn probe_cmd_true_returns_zero() {
        assert_eq!(probe_cmd(&["true".into()]).expect("probe true"), 0);
    }

    #[test]
    fn probe_cmd_false_returns_one() {
        assert_eq!(probe_cmd(&["false".into()]).expect("probe false"), 1);
    }

    #[test]
    fn probe_cmd_not_found_returns_io_error() {
        assert!(probe_cmd(&["nonexistent_cmd_zxy123".into()]).is_err());
    }

    #[test]
    fn probe_cmd_empty_returns_error() {
        assert!(probe_cmd(&[]).is_err());
    }

    #[test]
    fn process_runner_run_true_returns_zero() {
        let runner = ProcessRunner;
        assert_eq!(runner.run(&["true".into()]).expect("run true"), 0);
    }

    #[test]
    fn process_runner_capture_echo_returns_status_and_stdout() {
        let runner = ProcessRunner;
        let (status, out) = runner
            .capture(&["echo".into(), "hi".into()])
            .expect("capture");
        assert_eq!(status, 0);
        assert_eq!(out, "hi\n");
    }

    #[test]
    fn run_cmd_env_exposes_the_variable() {
        let cmd = vec![
            "sh".into(),
            "-c".into(),
            "test \"$GIT_TERMINAL_PROMPT\" = 0".into(),
        ];
        assert_eq!(
            run_cmd_env(&cmd, "GIT_TERMINAL_PROMPT", "0").expect("run env"),
            0
        );
    }

    #[test]
    fn run_cmd_env_surfaces_failure_exit_code() {
        let cmd = vec!["sh".into(), "-c".into(), "test -n \"$K\"".into()];
        assert_eq!(run_cmd_env(&cmd, "K", "").expect("run env"), 1);
    }

    #[test]
    fn run_cmd_env_not_found_returns_io_error() {
        assert!(run_cmd_env(&["nonexistent_cmd_zxy123".into()], "K", "v").is_err());
    }

    #[test]
    fn run_cmd_env_empty_returns_error() {
        assert!(run_cmd_env(&[], "K", "v").is_err());
    }

    #[test]
    fn process_runner_run_with_env_returns_zero() {
        assert_eq!(
            ProcessRunner
                .run_with_env(&["true".into()], "K", "v")
                .expect("run env"),
            0
        );
    }

    #[test]
    fn process_runner_probe_true_returns_zero() {
        assert_eq!(ProcessRunner.probe(&["true".into()]).expect("probe"), 0);
    }
}
