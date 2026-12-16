use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use rom::cache::BuildReportCache;

use crate::domain::error::Error;
use crate::infra::command::CommandRunner;
use crate::infra::exit::exit_code;

const CHILD_POLL_INTERVAL: Duration = Duration::from_millis(100);
// Backpressure the reader so a fast child cannot queue unbounded stderr.
const READ_CHUNK_CAPACITY: usize = 8;
const TIMER_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy)]
struct LiveTerminalSettings {
    ansi: bool,
    retire: bool,
}

fn live_terminal_settings(
    is_terminal: bool,
    term_dumb: bool,
    no_color: bool,
) -> LiveTerminalSettings {
    LiveTerminalSettings {
        ansi: is_terminal && !term_dumb && !no_color,
        retire: !is_terminal || term_dumb,
    }
}

#[cfg(test)]
fn test_live_terminal_settings() -> LiveTerminalSettings {
    // ROM needs real terminal geometry to render live frames.
    live_terminal_settings(rom::terminal::is_live(), false, false)
}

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

    fn capture_monitored(&self, cmd: &[String]) -> Result<(i32, String), Error> {
        capture_monitored_cmd(cmd)
    }

    fn is_dry_run(&self) -> bool {
        false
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

fn default_build_report_cache_path() -> io::Result<std::path::PathBuf> {
    BuildReportCache::default_cache_path().map_err(io::Error::other)
}

fn live_monitor_services(
    enabled: bool,
) -> io::Result<(Option<BuildReportCache>, Option<std::ffi::OsString>)> {
    if !enabled {
        return Ok((None, None));
    }
    enabled_monitor_services(default_build_report_cache_path(), rom_log_path())
}

fn enabled_monitor_services(
    history_path: io::Result<std::path::PathBuf>,
    log_path: Option<std::ffi::OsString>,
) -> io::Result<(Option<BuildReportCache>, Option<std::ffi::OsString>)> {
    let history = BuildReportCache::new(history_path?);
    Ok((Some(history), log_path))
}

fn rom_log_path() -> Option<std::ffi::OsString> {
    std::env::var_os("NH_ROM_LOG")
}
/// Run `cmd` with stderr parsed by ROM, capturing its stdout.
///
/// `nix build --print-out-paths` reports the built path on stdout while the
/// build log goes through the monitor on stderr, so both are needed.
pub(crate) fn capture_monitored_cmd(cmd: &[String]) -> Result<(i32, String), Error> {
    capture_monitored_with_services(cmd, live_monitor_services(!cfg!(test)))
}

/// Read a child's stdout, which stays small: out paths fit a pipe.
fn drain_stdout(reader: &mut dyn Read) -> Result<String, Error> {
    let mut buffer = Vec::new();
    reader.read_to_end(&mut buffer).map_err(Error::Io)?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

fn capture_monitored_with_services(
    cmd: &[String],
    services: io::Result<(Option<BuildReportCache>, Option<std::ffi::OsString>)>,
) -> Result<(i32, String), Error> {
    let (history, log_path) = services.map_err(Error::Io)?;
    let settings = live_terminal_settings(
        rom::terminal::is_live(),
        std::env::var("TERM").as_deref() == Ok("dumb"),
        std::env::var_os("NO_COLOR").is_some(),
    );
    let stderr = io::stderr();
    let mut output = stderr.lock();
    let mut renderer =
        LiveRenderer::new(&mut output, settings, history, log_path).map_err(Error::Io)?;
    let mut child = Command::new(program(cmd)?)
        .args(&cmd[1..])
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Error::Io)?;
    let child_stderr = child
        .stderr
        .take()
        .expect("the child stderr is piped above");
    let mut child_stdout = child
        .stdout
        .take()
        .expect("the child stdout is piped above");
    let status = run_live_monitored_child(&mut child, Box::new(child_stderr), &mut renderer)?;
    // The child has exited, so its stdout pipe can only report EOF.
    let stdout = drain_stdout(&mut child_stdout).expect("the child stdout is drained after exit");
    Ok((status, stdout))
}

fn run_live_monitored_child(
    child: &mut std::process::Child,
    stderr: Box<dyn Read + Send>,
    renderer: &mut LiveRenderer<'_>,
) -> Result<i32, Error> {
    let chunks = read_chunks(stderr);
    let mut poll_child = || child.try_wait();
    let monitor_result = run_live_monitor_with_renderer(&chunks, renderer, &mut poll_child);
    drop(chunks);
    let outcome = match monitor_result {
        Ok(outcome) => outcome,
        Err(error) => {
            // Cleanup is best-effort; retain the monitor error as the cause.
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    // A final presentation failure must not mask the rebuild's exit status.
    let _ = outcome.failed;
    Ok(exit_code(outcome.child_status))
}

fn read_chunks(mut input: Box<dyn Read + Send>) -> Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::sync_channel(READ_CHUNK_CAPACITY);
    std::thread::spawn(move || forward_chunks(input.as_mut(), &sender));
    receiver
}

fn forward_chunks(input: &mut dyn Read, sender: &mpsc::SyncSender<io::Result<Vec<u8>>>) {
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

#[cfg(test)]
fn render_failed(result: &io::Result<bool>) -> bool {
    result.is_err()
}

fn record_io_failure(result: &io::Result<()>, failed: &mut bool) {
    *failed |= result.is_err();
}

#[cfg(test)]
fn disable_live_terminal(
    terminal: &mut rom::terminal::LiveTerminal<&mut dyn Write>,
    failed: &mut bool,
) {
    *failed = true;
    let _ = terminal.retire();
}

#[cfg(test)]
fn handle_render_result(
    failed_render: bool,
    terminal: &mut rom::terminal::LiveTerminal<&mut dyn Write>,
    failed: &mut bool,
) {
    if failed_render {
        disable_live_terminal(terminal, failed);
    }
}

struct Recorder {
    file: BufWriter<File>,
    start: Instant,
    partial: Vec<u8>,
}

impl Recorder {
    fn new(file: File) -> Self {
        Self {
            file: BufWriter::new(file),
            start: Instant::now(),
            partial: Vec::new(),
        }
    }

    fn from_path(path: Option<std::ffi::OsString>) -> io::Result<Option<Self>> {
        let Some(path) = path else {
            return Ok(None);
        };
        let file = File::create(path)?;
        Ok(Some(Self::new(file)))
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.partial.extend_from_slice(bytes);
        let Some(end) = self.partial.iter().rposition(|&byte| byte == b'\n') else {
            return Ok(());
        };
        let elapsed = self.start.elapsed().as_secs_f64();
        for line in String::from_utf8_lossy(&self.partial[..end]).split('\n') {
            write_recorded_line(&mut self.file, elapsed, line)?;
        }
        self.partial.drain(..=end);
        self.file.flush()
    }
}

fn write_recorded_line(writer: &mut dyn Write, elapsed: f64, line: &str) -> io::Result<()> {
    write!(writer, "{{\"t\":{elapsed},\"line\":")?;
    write_json_string(writer, line)?;
    writer.write_all(b"}\n")
}

fn write_json_string(writer: &mut dyn Write, value: &str) -> io::Result<()> {
    writer.write_all(b"\"")?;
    for character in value.chars() {
        write_json_character(writer, character)?;
    }
    writer.write_all(b"\"")
}

fn write_json_character(writer: &mut dyn Write, character: char) -> io::Result<()> {
    match character {
        '"' => writer.write_all(b"\\\""),
        '\\' => writer.write_all(b"\\\\"),
        '\n' => writer.write_all(b"\\n"),
        '\r' => writer.write_all(b"\\r"),
        '\t' => writer.write_all(b"\\t"),
        character if character <= '\u{1f}' => write!(writer, "\\u{:04x}", character as u32),
        character => {
            let mut encoded = [0; 4];
            writer.write_all(character.encode_utf8(&mut encoded).as_bytes())
        }
    }
}

struct LiveMonitorOutcome {
    failed: bool,
    child_status: ExitStatus,
}

struct LiveRenderer<'a> {
    stream: rom::StreamEngine,
    terminal: rom::terminal::LiveTerminal<&'a mut dyn Write>,
    render: rom::RenderConfig,
    last_frame: Instant,
    dirty: bool,
    failed: bool,
    history: Option<BuildReportCache>,
    recorder: Option<Recorder>,
}

impl<'a> LiveRenderer<'a> {
    fn new(
        output: &'a mut dyn Write,
        settings: LiveTerminalSettings,
        history: Option<BuildReportCache>,
        log_path: Option<std::ffi::OsString>,
    ) -> io::Result<Self> {
        let recorder = Recorder::from_path(log_path)?;
        Self::build(output, settings, history, recorder)
    }

    fn build(
        output: &'a mut dyn Write,
        settings: LiveTerminalSettings,
        history: Option<BuildReportCache>,
        recorder: Option<Recorder>,
    ) -> io::Result<Self> {
        let config = rom::Config::default();
        let mut render = config.render;
        render.ansi = settings.ansi;
        let mut stream = rom::StreamEngine::new(config.engine);
        stream
            .engine_mut()
            .set_resolver(rom::FilesystemResolver::default());
        if let Some(history) = &history {
            stream.engine_mut().load_history(history);
        }
        let mut terminal = rom::terminal::LiveTerminal::new(output);
        if settings.retire {
            terminal.retire()?;
        }
        Ok(Self {
            stream,
            terminal,
            render,
            last_frame: Instant::now(),
            dirty: false,
            failed: false,
            history,
            recorder,
        })
    }

    fn start(&mut self) -> io::Result<()> {
        self.terminal.render(
            self.stream.engine().state(),
            &self.render,
            rom::state::current_time(),
            false,
        )?;
        Ok(())
    }

    fn is_retired(&self) -> bool {
        self.terminal.is_retired()
    }

    fn wait_interval(&self) -> Duration {
        if self.dirty || (!self.is_retired() && self.stream.engine().state().has_unfinished()) {
            self.terminal
                .frame_interval()
                .saturating_sub(self.last_frame.elapsed())
        } else {
            self.terminal.frame_interval()
        }
    }

    fn process_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(recorder) = &mut self.recorder {
            recorder.write(bytes)?;
        }
        let processed = self
            .stream
            .push_at(bytes, rom::state::current_time())
            .map_err(io::Error::other)?;
        self.dirty |= processed.changed || !processed.output.is_empty();
        write_rom_output(processed.output, &mut self.terminal, &self.render)
    }

    fn tick(&mut self) -> io::Result<()> {
        let now = Instant::now();
        let time = rom::state::current_time();
        self.dirty |= self.stream.engine_mut().poll_lookups(time);
        let animating = !self.is_retired() && self.stream.engine().state().has_unfinished();
        let frame_due = now.duration_since(self.last_frame) >= self.terminal.frame_interval();
        let timer_due = now.duration_since(self.last_frame) >= TIMER_INTERVAL;
        if ((self.dirty || animating) && frame_due) || timer_due {
            self.terminal
                .render(self.stream.engine().state(), &self.render, time, false)?;
            self.last_frame = now;
            self.dirty = false;
        }
        Ok(())
    }

    fn finish_frame(&mut self, time: f64, result: &io::Result<bool>) {
        if result.is_err() {
            self.failed = true;
        } else if self.is_retired() {
            record_io_failure(
                &self
                    .terminal
                    .append_final(self.stream.engine().state(), &self.render, time),
                &mut self.failed,
            );
        }
        self.failed |= self.terminal.finish().is_err();
    }

    fn finish(&mut self, succeeded: bool) {
        let time = rom::state::current_time();
        let Ok(finished) = self.stream.finish_at(time) else {
            self.failed = true;
            return;
        };
        record_io_failure(
            &write_rom_output(finished.output, &mut self.terminal, &self.render),
            &mut self.failed,
        );
        if succeeded {
            self.stream.engine_mut().mark_planned_available();
        }
        let result = self
            .terminal
            .render(self.stream.engine().state(), &self.render, time, true);
        self.finish_frame(time, &result);
        if let Some(history) = &self.history
            && self.stream.engine().save_history(history).is_err()
        {
            self.failed = true;
        }
    }
}

/// Renders ROM's live dashboard until both stderr is drained and the child exits.
#[cfg(test)]
fn run_live_monitor(
    input: &Receiver<io::Result<Vec<u8>>>,
    renderer: &mut LiveRenderer<'_>,
    poll_child: &mut dyn FnMut() -> io::Result<Option<ExitStatus>>,
) -> Result<LiveMonitorOutcome, Error> {
    run_live_monitor_with_renderer(input, renderer, poll_child)
}

fn run_live_monitor_with_renderer(
    input: &Receiver<io::Result<Vec<u8>>>,
    renderer: &mut LiveRenderer<'_>,
    poll_child: &mut dyn FnMut() -> io::Result<Option<ExitStatus>>,
) -> Result<LiveMonitorOutcome, Error> {
    renderer.start().map_err(Error::Io)?;
    let mut child_status = None;
    let mut stream_ended = false;
    let child_status = loop {
        if child_status.is_none() {
            child_status = poll_child().map_err(Error::Io)?;
        }
        if stream_ended {
            if let Some(status) = child_status {
                break status;
            }
            std::thread::sleep(CHILD_POLL_INTERVAL);
            continue;
        }
        match input.recv_timeout(renderer.wait_interval()) {
            Ok(Ok(bytes)) => renderer.process_bytes(&bytes).map_err(Error::Io)?,
            Ok(Err(error)) => return Err(Error::Io(error)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => stream_ended = true,
        }
        renderer.tick().map_err(Error::Io)?;
    };
    renderer.finish(child_status.success());
    Ok(LiveMonitorOutcome {
        failed: renderer.failed
            || renderer.stream.engine().state().has_errors()
            || renderer.stream.engine().state().has_unfinished(),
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

#[cfg(test)]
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

#[cfg(test)]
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

    #[test]
    fn recorder_writes_jsonl_with_escaped_lines() {
        let mut output = Vec::new();
        write_recorded_line(
            &mut output,
            1.25,
            "quote: \"\\\" tab:\t newline:\n carriage:\r control:\u{1} é",
        )
        .expect("write recorded line");
        assert_eq!(
            output,
            b"{\"t\":1.25,\"line\":\"quote: \\\"\\\\\\\" tab:\\t newline:\\n carriage:\\r control:\\u0001 \xc3\xa9\"}\n"
        );
    }

    #[test]
    fn recorder_serialization_propagates_writer_errors() {
        assert!(write_recorded_line(&mut FailingWriter, 1.0, "record").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn recorder_propagates_log_flush_errors() {
        let file = File::create("/dev/full").expect("open full device");
        let mut recorder = Recorder::new(file);
        let mut record = vec![b'a'; 16 * 1024];
        record.push(b'\n');
        assert!(recorder.write(&record).is_err());
    }

    #[test]
    fn recorder_keeps_partial_lines_until_a_newline() {
        let path =
            std::env::temp_dir().join(format!("rx-rom-recorder-{}.jsonl", std::process::id()));
        let mut recorder = Recorder::from_path(Some(path.as_os_str().to_owned()))
            .expect("open recorder log")
            .expect("path creates a recorder");
        recorder.write(b"first").expect("buffer partial line");
        assert_eq!(
            File::open(&path)
                .expect("open recorder fixture")
                .metadata()
                .expect("metadata")
                .len(),
            0
        );
        recorder
            .write(b" line\nsecond\npartial")
            .expect("write complete lines");
        drop(recorder);
        let json_lines = std::fs::read_to_string(&path).expect("read recorder fixture");
        std::fs::remove_file(path).expect("remove recorder fixture");
        assert!(json_lines.contains("\"line\":\"first line\""));
        assert!(json_lines.contains("\"line\":\"second\""));
        assert!(!json_lines.contains("partial"));
        assert_eq!(json_lines.lines().count(), 2);
    }

    #[test]
    fn recorder_serialization_propagates_json_string_errors() {
        let mut writer = FailingAfter {
            writes: 0,
            fail_on: 4,
        };
        assert!(write_recorded_line(&mut writer, 1.0, "record").is_err());
    }

    #[test]
    fn recorder_serialization_propagates_character_errors() {
        let mut writer = FailingAfter {
            writes: 0,
            fail_on: 5,
        };
        assert!(write_recorded_line(&mut writer, 1.0, "record").is_err());
    }

    #[test]
    fn recorder_rejects_a_directory_as_the_log_file() {
        assert!(Recorder::from_path(Some(std::env::temp_dir().into_os_string())).is_err());
    }

    #[test]
    fn recorder_is_disabled_without_a_log_path() {
        assert!(
            Recorder::from_path(None)
                .expect("no recorder without a path")
                .is_none()
        );
    }

    #[test]
    fn default_history_path_comes_from_rom() {
        let path = default_build_report_cache_path().expect("default ROM history path");
        assert!(path.ends_with("rom/build-reports-v1.csv"));
    }

    #[test]
    fn live_renderer_retires_when_terminal_settings_require_it() {
        let settings = LiveTerminalSettings {
            ansi: false,
            retire: true,
        };
        let mut output = Vec::new();
        let renderer = LiveRenderer::new(&mut output, settings, None, None)
            .expect("retire append-only renderer");
        assert!(renderer.terminal.is_retired());
    }

    struct FailingFlush;

    impl Write for FailingFlush {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("injected flush failure"))
        }
    }

    #[test]
    fn live_renderer_propagates_terminal_retirement_errors() {
        let mut writer = FailingFlush;
        assert_eq!(writer.write(b"pending").expect("write fixture"), 7);
        let settings = LiveTerminalSettings {
            ansi: false,
            retire: true,
        };
        assert!(LiveRenderer::new(&mut FailingFlush, settings, None, None).is_err());
    }

    #[test]
    fn live_renderer_records_stderr_chunks() {
        let path =
            std::env::temp_dir().join(format!("rx-rom-renderer-{}.jsonl", std::process::id()));
        let mut output = Vec::new();
        let mut renderer = LiveRenderer::new(
            &mut output,
            test_live_terminal_settings(),
            None,
            Some(path.as_os_str().to_owned()),
        )
        .expect("initialize renderer with recorder");
        renderer
            .process_bytes(b"plain output\n")
            .expect("record stderr");
        drop(renderer);
        let json_lines = std::fs::read_to_string(&path).expect("read renderer log");
        std::fs::remove_file(path).expect("remove renderer log");
        assert!(json_lines.contains("\"line\":\"plain output\""));
    }

    #[test]
    fn live_renderer_propagates_recorder_creation_errors() {
        let mut output = Vec::new();
        assert!(
            LiveRenderer::new(
                &mut output,
                test_live_terminal_settings(),
                None,
                Some(std::env::temp_dir().into_os_string()),
            )
            .is_err()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn live_renderer_propagates_recorder_write_errors() {
        let mut output = Vec::new();
        let mut renderer = LiveRenderer::new(
            &mut output,
            test_live_terminal_settings(),
            None,
            Some(std::ffi::OsString::from("/dev/full")),
        )
        .expect("open full device as recorder");
        assert!(renderer.process_bytes(b"record\n").is_err());
    }

    #[test]
    fn live_monitor_services_can_be_disabled_or_resolved() {
        let (history, log_path) = live_monitor_services(false).expect("disable monitor services");
        assert!(history.is_none() && log_path.is_none());

        let (history, log_path) = live_monitor_services(true).expect("resolve monitor services");
        assert!(history.is_some());
        assert_eq!(log_path.is_some(), rom_log_path().is_some());
        assert!(enabled_monitor_services(Err(io::Error::other("history path")), None).is_err());
        assert!(
            capture_monitored_with_services(&[], Err(io::Error::other("monitor services")),)
                .is_err()
        );
    }

    #[test]
    fn renderer_loads_and_saves_an_injected_history_cache() {
        let directory = std::env::temp_dir().join(format!("rx-rom-history-{}", std::process::id()));
        std::fs::create_dir(&directory).expect("create history fixture directory");
        let cache = BuildReportCache::new(directory.join("history.csv"));
        let mut output = Vec::new();
        let mut renderer = LiveRenderer::new(
            &mut output,
            test_live_terminal_settings(),
            Some(cache),
            None,
        )
        .expect("initialize renderer with history");
        renderer.finish(true);
        assert!(!renderer.failed);
        drop(renderer);
        std::fs::remove_dir_all(directory).expect("remove history fixture directory");
    }

    #[test]
    fn renderer_marks_a_history_save_error() {
        let history_path =
            std::env::temp_dir().join(format!("rx-rom-history-error-{}", std::process::id()));
        std::fs::create_dir(&history_path).expect("create invalid cache target directory");
        let lock_path = history_path.with_extension("lock");
        let mut output = Vec::new();
        let cache = BuildReportCache::new(history_path.clone());
        let mut renderer = LiveRenderer::new(
            &mut output,
            test_live_terminal_settings(),
            Some(cache),
            None,
        )
        .expect("initialize renderer with invalid history target");
        renderer.finish(true);
        assert!(renderer.failed);
        drop(renderer);
        std::fs::remove_dir_all(history_path).expect("remove invalid cache target");
        std::fs::remove_file(lock_path).expect("remove cache lock fixture");
    }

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
            ("unfinished", "100", "30"),
            ("partial", "100", "30"),
            ("active", "100", "30"),
            ("continuous", "100", "30"),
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
            ("interrupt-probe", "100", "30"),
            ("io-finish", "100", "30"),
        ] {
            let transcript = run_rom_pty_case(&executable, mode, cols, rows);
            if mode == "valid" {
                assert!(transcript.contains("\u{1b}[?2026h"), "{transcript:?}");
                assert!(transcript.contains("plain passthrough"));
            } else if mode == "partial" {
                assert!(transcript.find("partial prompt>") < transcript.find("child-done"));
            } else if mode == "active" || mode == "continuous" {
                let done = transcript.find("child-done").expect("child completion");
                assert!(
                    transcript[..done].contains("\u{f04b}\u{a0}1"),
                    "{mode}: {transcript:?}"
                );
            }
        }
        let failed = run_rom_failed_case(&executable);
        let marker = failed.find("child-failed").expect("failure status marker");
        let active = failed
            .find("\u{f04b}\u{a0}1")
            .expect("active ROM frame before child failure");
        assert!(active < marker);
        assert!(
            failed[..marker].contains("Input ended with 1 unfinished activity"),
            "{failed:?}"
        );
        assert!(failed.contains("failure-diagnostic"));
        run_rom_interactive_case(&executable);
        run_rom_interrupt_case(&executable);
    }

    #[cfg(target_os = "linux")]
    fn run_rom_child(mode: &str) {
        assert!(rom::terminal::is_live());
        if mode.starts_with("io-") {
            run_live_monitor_failure(mode);
            return;
        }
        if mode == "failed" {
            let command = [
                String::from("sh"),
                String::from("-c"),
                String::from(
                    r#"printf '%s\n' '@nix {"action":"start","id":10,"level":3,"parent":0,"text":"building demo","type":105,"fields":["/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv","",1,1]}' >&2; IFS= read -r answer; printf 'failure-diagnostic\n' >&2; exit 1"#,
                ),
            ];
            assert_eq!(capture_monitored_cmd(&command).expect("failed child").0, 1);
            io::stderr()
                .write_all(b"child-failed\n")
                .expect("write failure marker");
            return;
        }
        if mode.starts_with("interrupt") {
            let command = interrupt_child_command(mode == "interrupt");
            assert!(capture_monitored_cmd(&command).is_ok());
            return;
        }
        if mode == "continuous" {
            run_rom_continuous_case();
            return;
        }
        let script = match mode {
            "unfinished" | "active" => {
                r#"printf '%s\n' '@nix {"action":"start","id":10,"level":3,"parent":0,"text":"building demo","type":105,"fields":["/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv","",1,1]}' >&2"#
            }
            "partial" => "printf 'partial prompt> ' >&2; sleep 1; printf 'child-done\\n' >&2",
            "stdin" => {
                "printf '@nix {\"action\":\"msg\",\"level\":3,\"msg\":\"prompt\"}\\npartial prompt> ' >&2; IFS= read -r answer; printf 'child-done\\n' >&2"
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
        assert_eq!(
            capture_monitored_cmd(&command)
                .expect("run monitored child")
                .0,
            0
        );
    }

    #[cfg(target_os = "linux")]
    fn run_rom_continuous_case() {
        let stderr = io::stderr();
        let mut output = stderr.lock();
        let mut renderer = test_renderer(&mut output);
        renderer.last_frame = Instant::now()
            .checked_sub(Duration::from_secs(2))
            .expect("monotonic clock has exceeded two seconds");
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Ok(b"@nix {\"action\":\"start\",\"id\":10,\"level\":3,\"parent\":0,\"text\":\"building demo\",\"type\":105,\"fields\":[\"/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv\",\"\",1,1]}\n".to_vec()))
            .expect("send ROM start event");
        sender
            .send(Ok(b"child-done\n".to_vec()))
            .expect("send completion marker");
        drop(sender);
        let mut poll_child = poll_success_status;
        run_live_monitor(&receiver, &mut renderer, &mut poll_child)
            .expect("render between queued chunks");
    }

    #[cfg(target_os = "linux")]
    fn interrupt_child_command(wait_for_interrupt: bool) -> [String; 3] {
        let script = if wait_for_interrupt {
            r#"printf '%s\n' '@nix {"action":"start","id":10,"level":3,"parent":0,"text":"building demo","type":105,"fields":["/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-demo.drv","",1,1]}' >&2; sleep 30"#
        } else {
            "true"
        };
        [String::from("sh"), String::from("-c"), String::from(script)]
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn interrupt_child_command_supports_waiting_and_immediate_modes() {
        assert!(interrupt_child_command(true)[2].contains("sleep 30"));
        assert_eq!(interrupt_child_command(false)[2], "true");
    }

    #[cfg(target_os = "linux")]
    fn run_rom_pty_case(
        executable: &std::path::Path,
        mode: &str,
        cols: &str,
        rows: &str,
    ) -> String {
        let command = format!(
            "stty cols {cols} rows {rows}; TERM=xterm-256color NERD_FONTS=1 RX_ROM_PTY_CHILD={mode} {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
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
    fn run_rom_failed_case(executable: &std::path::Path) -> String {
        let command = format!(
            "stty cols 100 rows 30; TERM=xterm-256color NERD_FONTS=1 RX_ROM_PTY_CHILD=failed {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
            shell_quote(&executable.display().to_string())
        );
        let mut child = Command::new("script")
            .args(["-qefc", &command, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start failed-build pseudo-terminal");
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
                    .expect("active ROM frame before failed-build completion"),
            );
        }
        child_stdin
            .write_all(b"fail\n")
            .expect("release failed child");
        drop(child_stdin);
        assert!(child.wait().expect("wait for failed build pty").success());
        reader.join().expect("join failed-build pty reader");
        transcript.extend(receiver.try_iter().flatten());
        String::from_utf8_lossy(&transcript).into_owned()
    }

    #[cfg(target_os = "linux")]
    fn run_rom_interrupt_case(executable: &std::path::Path) {
        let command = format!(
            "stty cols 100 rows 30; TERM=xterm-256color NERD_FONTS=1 RX_ROM_PTY_CHILD=interrupt {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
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
        assert_eq!(
            child.wait().expect("wait for interrupted pty").code(),
            Some(130)
        );
        reader.join().expect("join interrupt pty reader");
        transcript.extend(receiver.try_iter().flatten());
        let transcript = String::from_utf8_lossy(&transcript);
        let interrupt = transcript.rfind("^C").expect("terminal echoed Ctrl-C");
        assert!(
            !transcript[interrupt..].contains("\x1b[2K"),
            "ROM graph was unexpectedly cleared after Ctrl-C: {transcript:?}"
        );
    }

    #[cfg(target_os = "linux")]
    fn run_rom_interactive_case(executable: &std::path::Path) {
        let command = format!(
            "stty cols 100 rows 30; TERM=xterm-256color NERD_FONTS=1 RX_ROM_PTY_CHILD=stdin {} --exact infra::process::tests::run_monitored_renders_rom_dashboard_on_a_tty --nocapture",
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

    fn test_renderer(output: &mut dyn Write) -> LiveRenderer<'_> {
        LiveRenderer::new(output, test_live_terminal_settings(), None, None)
            .expect("initialize test renderer")
    }

    fn run_live_monitor_failure(mode: &str) {
        if mode == "io-read" {
            let mut output = Vec::new();
            let mut renderer = test_renderer(&mut output);
            let mut poll_child = poll_success_status;
            assert!(
                run_live_monitor(
                    &read_chunks(Box::new(FailingReader)),
                    &mut renderer,
                    &mut poll_child,
                )
                .is_err()
            );
            return;
        }
        let input: &[u8] = match mode {
            "io-parse-retire" | "io-parse-write" => b"@nix invalid\n",
            "io-render" | "io-tick-render" => {
                b"@nix {\"action\":\"msg\",\"level\":3,\"msg\":\"from child\"}\n"
            }
            "io-initial" => b"first chunk",
            "io-finish-retire" | "io-finish-record" => b"@nix {\"action\":",
            _ => b"",
        };
        let fail_on = match mode {
            "io-initial" => 1,
            "io-parse-retire" | "io-render" | "io-tick-render" | "io-finish-retire"
            | "io-final-render" => 2,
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
        let mut renderer = test_renderer(&mut writer);
        if mode == "io-tick-render" {
            renderer.last_frame = Instant::now()
                .checked_sub(Duration::from_secs(2))
                .expect("monotonic clock has exceeded two seconds");
        }
        let mut poll_child = poll_success_status;
        let result = run_live_monitor(&receiver, &mut renderer, &mut poll_child);
        if matches!(
            mode,
            "io-initial" | "io-parse-retire" | "io-parse-write" | "io-tick-render"
        ) {
            assert!(result.is_err(), "{mode}: monitor error was not propagated");
        } else {
            let result = result.expect("monitor with completed child");
            assert_eq!(result.failed, mode != "io-default", "{mode}");
        }
    }

    #[test]
    fn process_runner_is_not_a_dry_run() {
        assert!(!ProcessRunner.is_dry_run());
    }

    #[test]
    fn drain_stdout_reads_the_child_output() {
        let mut reader: &[u8] = b"/nix/store/hash-system\n";
        assert_eq!(
            drain_stdout(&mut reader).expect("drain"),
            "/nix/store/hash-system\n"
        );
    }

    #[test]
    fn drain_stdout_propagates_read_errors() {
        assert!(drain_stdout(&mut FailingReader).is_err());
    }

    #[test]
    fn forward_chunks_stops_when_the_receiver_is_gone() {
        let (sender, receiver) = mpsc::sync_channel(READ_CHUNK_CAPACITY);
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
    fn live_monitor_propagates_a_tick_render_error() {
        let executable = std::env::current_exe().expect("test executable");
        run_rom_pty_case(&executable, "io-tick-render", "100", "30");
    }

    #[test]
    fn live_renderer_appends_a_frame_when_render_is_already_final() {
        let mut output = Vec::new();
        let mut renderer =
            LiveRenderer::new(&mut output, test_live_terminal_settings(), None, None)
                .expect("initialize renderer");
        renderer.finish_frame(0.0, &Ok(false));
        assert!(!renderer.failed);
    }

    #[test]
    fn run_live_monitor_returns_a_child_poll_error() {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let mut output = Vec::new();
        let mut renderer = test_renderer(&mut output);
        let mut poll_child = || Err(io::Error::other("child poll failed"));
        assert!(run_live_monitor(&receiver, &mut renderer, &mut poll_child).is_err());
    }

    #[test]
    fn monitor_error_preserves_an_already_exited_child() {
        let mut child = Command::new("true")
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn completed child");
        child.wait().expect("wait for completed child");
        let mut output = Vec::new();
        let mut renderer =
            LiveRenderer::new(&mut output, test_live_terminal_settings(), None, None)
                .expect("initialize renderer");
        assert!(
            run_live_monitored_child(
                &mut child,
                Box::new(io::Cursor::new(b"@nix invalid\n")),
                &mut renderer,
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
        let mut output = Vec::new();
        let mut renderer = test_renderer(&mut output);
        let result = run_live_monitor(&receiver, &mut renderer, &mut poll_child)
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
        let mut output = Vec::new();
        let mut renderer = test_renderer(&mut output);
        let mut poll_child = || Command::new("false").status().map(Some);
        let result = run_live_monitor(&receiver, &mut renderer, &mut poll_child)
            .expect("monitor failed child");
        assert_eq!(result.child_status.code(), Some(1));
        assert!(result.failed);
    }

    #[test]
    fn monitored_command_propagates_renderer_creation_errors() {
        let services = Ok((None, Some(std::env::temp_dir().into_os_string())));
        assert!(capture_monitored_with_services(&[String::from("true")], services).is_err());
    }

    #[test]
    fn run_live_monitor_finishes_an_incomplete_record() {
        run_live_monitor_failure("io-finish-retire");
    }

    #[test]
    fn live_terminal_settings_match_nh_color_and_dumb_terminal_rules() {
        let live = live_terminal_settings(true, false, false);
        assert!(live.ansi && !live.retire);

        let no_color = live_terminal_settings(true, false, true);
        assert!(!no_color.ansi && !no_color.retire);

        let dumb = live_terminal_settings(true, true, false);
        assert!(!dumb.ansi && dumb.retire);

        let redirected = live_terminal_settings(false, false, false);
        assert!(!redirected.ansi && redirected.retire);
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
    fn handle_render_result_keeps_a_healthy_terminal_live() {
        let mut output = Vec::new();
        let writer: &mut dyn Write = &mut output;
        let mut terminal = rom::terminal::LiveTerminal::new(writer);
        let mut failed = false;
        handle_render_result(false, &mut terminal, &mut failed);
        assert!(!failed && !terminal.is_retired());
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
    fn run_monitored_keeps_the_command_status() {
        assert_eq!(
            capture_monitored_cmd(&["true".into()])
                .expect("monitor true")
                .0,
            0
        );
        assert_eq!(
            capture_monitored_cmd(&["false".into()])
                .expect("monitor false")
                .0,
            1
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn run_monitored_terminates_the_child_when_rom_rejects_an_invalid_record() {
        let pid_path =
            std::env::temp_dir().join(format!("rx-rom-child-{}.pid", std::process::id()));
        let command = [
            String::from("sh"),
            String::from("-c"),
            format!(
                r#"printf '%s' "$$" > {}; printf '@nix invalid\n' >&2; exec sleep 30"#,
                shell_quote(&pid_path.display().to_string())
            ),
        ];
        let started = Instant::now();
        assert!(capture_monitored_cmd(&command).is_err());
        let pid = std::fs::read_to_string(&pid_path)
            .expect("child writes its pid")
            .parse::<u32>()
            .expect("parse child pid");
        std::fs::remove_file(pid_path).expect("remove child pid fixture");
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
    }
    #[test]
    fn run_monitored_empty_command_returns_error() {
        assert!(capture_monitored_cmd(&[]).is_err());
    }

    #[test]
    fn run_monitored_missing_command_returns_io_error() {
        assert!(capture_monitored_cmd(&["nonexistent_cmd_zxy".into()]).is_err());
    }

    #[test]
    fn process_runner_capture_monitored_returns_zero() {
        assert_eq!(
            ProcessRunner
                .capture_monitored(&["true".into()])
                .expect("capture monitored")
                .0,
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
        assert_eq!(capture_monitored_cmd(&cmd).expect("monitor message").0, 0);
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
