use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use crate::domain::error::Error;
use crate::infra::command::CommandRunner;
use crate::infra::exit::exit_code;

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
    if rom::terminal::is_live() {
        let chunks = read_chunks(Box::new(stderr));
        let _ = run_live_monitor(&chunks, &mut output);
        let mut wait = || child.wait();
        return wait_exit_code(&mut wait);
    }
    let mut stderr = io::BufReader::new(stderr);
    let monitor_failed = rom::Monitor::new(rom::Config::default(), &mut output)
        .process_stream(&mut stderr)
        .is_err();
    let mut wait = || child.wait();
    finish_monitored(monitor_failed, &mut stderr, &mut output, &mut wait)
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

fn disable_live_terminal(
    terminal: &mut rom::terminal::LiveTerminal<&mut dyn Write>,
    failed: &mut bool,
    passthrough: &mut bool,
) {
    *failed = true;
    *passthrough = true;
    let _ = terminal.retire();
}

fn handle_render_result(
    failed_render: bool,
    terminal: &mut rom::terminal::LiveTerminal<&mut dyn Write>,
    failed: &mut bool,
    passthrough: &mut bool,
) {
    if failed_render {
        disable_live_terminal(terminal, failed, passthrough);
    }
}

/// Renders ROM's live dashboard while consuming the child's stderr stream.
fn run_live_monitor(input: &Receiver<io::Result<Vec<u8>>>, output: &mut dyn Write) -> bool {
    let start = Instant::now();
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
    let mut passthrough = failed;
    loop {
        match input.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(bytes)) if passthrough => {
                let _ = terminal.write_passthrough(&bytes);
            }
            Ok(Ok(bytes)) => {
                let time = start.elapsed().as_secs_f64();
                if let Ok(processed) = stream.push_at(&bytes, time) {
                    if write_rom_output(processed.output, &mut terminal, &render).is_err()
                        || render_failed(&terminal.render(
                            stream.engine().state(),
                            &render,
                            time,
                            false,
                        ))
                    {
                        disable_live_terminal(&mut terminal, &mut failed, &mut passthrough);
                    }
                } else {
                    disable_live_terminal(&mut terminal, &mut failed, &mut passthrough);
                    let _ = terminal.write_passthrough(&bytes);
                }
            }
            Ok(Err(_)) => {
                disable_live_terminal(&mut terminal, &mut failed, &mut passthrough);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if !passthrough => {
                let time = start.elapsed().as_secs_f64();
                let engine = stream.engine_mut();
                engine.poll_lookups(time);
                engine.sample_usage(time);
                let render_result = terminal.render(stream.engine().state(), &render, time, false);
                handle_render_result(
                    render_failed(&render_result),
                    &mut terminal,
                    &mut failed,
                    &mut passthrough,
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if !passthrough {
        let time = start.elapsed().as_secs_f64();
        if let Ok(finished) = stream.finish_at(time) {
            if write_rom_output(finished.output, &mut terminal, &render).is_err() {
                failed = true;
            }
            match terminal.render(stream.engine().state(), &render, time, true) {
                Ok(true) => failed |= terminal.finish().is_err(),
                Ok(false) => {
                    failed |= terminal
                        .append_final(stream.engine().state(), &render, time)
                        .is_err();
                }
                Err(_) => failed = true,
            }
        } else {
            failed = true;
            let _ = terminal.retire();
        }
    }
    failed || stream.engine().state().has_errors() || stream.engine().state().has_unfinished()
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
            ("io-record-log", "10", "4"),
            ("io-record-bytes", "10", "4"),
            ("io-render", "100", "30"),
            ("io-finish-record", "100", "30"),
            ("io-default", "100", "30"),
            ("io-finish-retire", "100", "30"),
            ("io-finish-output", "10", "4"),
            ("io-final-render", "100", "30"),
            ("io-finish", "100", "30"),
            ("io-final-append", "10", "4"),
        ] {
            let transcript = run_rom_pty_case(&executable, mode, cols, rows);
            if mode == "valid" {
                assert!(transcript.contains("\u{1b}[?2026h"), "{transcript:?}");
                assert!(transcript.contains("plain passthrough"));
            } else if mode == "invalid" {
                assert!(transcript.contains("@nix invalid"));
            } else if mode == "partial" {
                assert!(transcript.find("partial prompt>") < transcript.find("child-done"));
            } else if mode == "active" {
                let done = transcript.find("child-done").expect("child completion");
                assert!(transcript[..done].contains("\u{f04b}\u{a0}1"));
            }
        }
        run_rom_interactive_case(&executable);
    }

    #[cfg(target_os = "linux")]
    fn run_rom_child(mode: &str) {
        assert!(rom::terminal::is_live());
        if mode.starts_with("io-") {
            run_live_monitor_failure(mode);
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
        assert!(output.status.success(), "{mode}");
        String::from_utf8_lossy(&output.stdout).into_owned()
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

    fn run_live_monitor_failure(mode: &str) {
        if mode == "io-read" {
            assert!(run_live_monitor(
                &read_chunks(Box::new(FailingReader)),
                &mut Vec::new()
            ));
            return;
        }
        let input: &[u8] = match mode {
            "io-parse-retire" | "io-parse-write" => b"@nix invalid\n",
            "io-record-log" | "io-render" => {
                b"@nix {\"action\":\"msg\",\"level\":3,\"msg\":\"from child\"}\n"
            }
            "io-record-bytes" => b"plain passthrough\n",
            "io-initial" => b"first chunk",
            "io-finish-retire" | "io-finish-record" => b"@nix {\"action\":",
            "io-finish-output" => b"@ni",
            _ => b"",
        };
        let fail_on = match mode {
            "io-initial" | "io-record-log" | "io-record-bytes" | "io-finish-output"
            | "io-final-append" => 1,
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
        let result = run_live_monitor(&receiver, &mut writer);
        assert_eq!(result, mode != "io-default", "{mode}");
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

    #[test]
    fn handle_render_result_disables_a_failed_terminal() {
        let mut output = Vec::new();
        let writer: &mut dyn Write = &mut output;
        let mut terminal = rom::terminal::LiveTerminal::new(writer);
        let mut failed = false;
        let mut passthrough = false;
        handle_render_result(
            render_failed(&Err(io::Error::other("render"))),
            &mut terminal,
            &mut failed,
            &mut passthrough,
        );
        assert!(failed && passthrough);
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
