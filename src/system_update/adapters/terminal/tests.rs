use std::io::{self, Read};

use super::*;
use crate::domain::config::{Pipeline, Rollback, Step};
// Test-facing wrappers that pin the colored palette, so assertions stay
// readable and the real functions keep a single palette parameter.
fn print_title(writer: &mut dyn Write, text: &str) -> Result<(), Error> {
    super::print_title(writer, text, Palette::COLOR)
}

fn confirm(
    reader: &mut dyn BufRead,
    writer: &mut dyn Write,
    default: bool,
    msg: Option<&str>,
) -> Result<bool, Error> {
    super::confirm(reader, writer, default, msg, Palette::COLOR)
}

fn print_config(writer: &mut dyn Write, config: &Config) -> Result<(), Error> {
    super::print_config(writer, config, Palette::COLOR)
}

fn terminal() -> TerminalIo {
    TerminalIo::new(Palette::COLOR, false)
}

/// Interactive terminal, so OSC 7501 reports are written to stdout.
fn terminal_with_osc() -> TerminalIo {
    TerminalIo::detect(Palette::COLOR, true, false)
}

fn test_config() -> Config {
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

// ------------------------------------------------------------------
// print_title / confirm / parse_confirm_response
// ------------------------------------------------------------------

#[test]
fn print_title_contains_text_and_ansi_codes() {
    let mut buf = Vec::new();
    assert!(print_title(&mut buf, "RX").is_ok());
    let s = String::from_utf8_lossy(&buf);
    assert!(s.contains("RX"));
    assert!(s.contains(ansi::BLUE));
    assert!(s.contains(ansi::RED));
    assert!(s.contains(ansi::RESET));
}

#[test]
fn parse_confirm_y_returns_true() {
    assert!(parse_confirm_response("y", false));
}

#[test]
fn parse_confirm_uppercase_y_returns_true() {
    assert!(parse_confirm_response("Y", false));
}

#[test]
fn parse_confirm_yes_returns_true() {
    assert!(parse_confirm_response("yes", false));
}

#[test]
fn parse_confirm_n_returns_false() {
    assert!(!parse_confirm_response("n", true));
}

#[test]
fn parse_confirm_no_returns_false() {
    assert!(!parse_confirm_response("no", true));
}

#[test]
fn parse_confirm_empty_with_true_default_returns_true() {
    assert!(parse_confirm_response("", true));
}

#[test]
fn parse_confirm_empty_with_false_default_returns_false() {
    assert!(!parse_confirm_response("", false));
}

#[test]
fn parse_confirm_mixed_case_with_padding_returns_true() {
    assert!(parse_confirm_response("  YeS  ", false));
}

#[test]
fn parse_confirm_garbage_returns_false() {
    assert!(!parse_confirm_response("xyz", true));
}

#[test]
fn confirm_reads_y_and_returns_true() {
    let mut reader = io::BufReader::new(b"y\n".as_slice());
    let mut writer = Vec::new();
    assert!(confirm(&mut reader, &mut writer, false, None).expect("confirm"));
}

#[test]
fn confirm_reads_n_and_returns_false() {
    let mut reader = io::BufReader::new(b"n\n".as_slice());
    let mut writer = Vec::new();
    assert!(!confirm(&mut reader, &mut writer, true, None).expect("confirm"));
}

#[test]
fn confirm_with_message_writes_message_to_writer() {
    let mut reader = io::BufReader::new(b"y\n".as_slice());
    let mut writer = Vec::new();
    assert!(confirm(&mut reader, &mut writer, false, Some("Sure")).is_ok());
    let output = String::from_utf8_lossy(&writer);
    assert!(output.contains("Sure"));
}

#[test]
fn confirm_empty_line_uses_default_true() {
    let mut reader = io::BufReader::new(b"\n".as_slice());
    let mut writer = Vec::new();
    assert!(confirm(&mut reader, &mut writer, true, None).expect("confirm"));
}

#[test]
fn confirm_closed_stdin_never_takes_the_default_yes() {
    // EOF is not a confirmation: piping an empty stdin must abort.
    let mut reader = io::BufReader::new(b"".as_slice());
    let mut writer = Vec::new();
    assert!(!confirm(&mut reader, &mut writer, true, None).expect("confirm"));
}

#[test]
fn failing_writer_flush_is_ok() {
    let mut writer = crate::test_support::FailingWriter;
    assert!(io::Write::flush(&mut writer).is_ok());
}

struct FailingReader;

impl io::Read for FailingReader {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(std::io::Error::other("fail"))
    }
}

impl BufRead for FailingReader {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        Err(std::io::Error::other("fail"))
    }
    fn consume(&mut self, _: usize) {}
}

#[test]
fn failing_reader_read_is_err() {
    let mut reader = FailingReader;
    let mut buf = [0u8; 1];
    assert!(reader.read(&mut buf).is_err());
}

#[test]
fn failing_reader_consume_is_noop() {
    let mut reader = FailingReader;
    reader.consume(0);
}

#[test]
fn print_title_error_propagation() {
    let mut writer = crate::test_support::FailingWriter;
    assert!(print_title(&mut writer, "Test").is_err());
}

#[test]
fn confirm_error_from_writer() {
    let mut reader = io::BufReader::new(b"y\n".as_slice());
    let mut writer = crate::test_support::FailingWriter;
    let result = confirm(&mut reader, &mut writer, false, None);
    assert!(result.is_err());
}

#[test]
fn confirm_error_from_writer_with_message() {
    let mut reader = io::BufReader::new(b"y\n".as_slice());
    let mut writer = crate::test_support::FailingWriter;
    let result = confirm(&mut reader, &mut writer, false, Some("Sure"));
    assert!(result.is_err());
}

#[test]
fn confirm_error_from_reader_read_line() {
    let mut reader = FailingReader;
    let mut writer = Vec::new();
    let result = confirm(&mut reader, &mut writer, true, None);
    assert!(result.is_err());
}

// ------------------------------------------------------------------
// print_config
// ------------------------------------------------------------------

#[test]
fn print_config_lists_an_explicit_step_selection() {
    let mut buf = Vec::new();
    let config = Config {
        pipeline: Pipeline::Only(vec![Step::Pull, Step::Diff]),
        ..test_config()
    };
    assert!(print_config(&mut buf, &config).is_ok());
    let rendered = String::from_utf8_lossy(&buf).into_owned();
    assert!(rendered.contains("only"));
    assert!(rendered.contains("pull,diff"));
}

#[test]
fn print_config_marks_an_undetected_hostname() {
    let mut buf = Vec::new();
    let config = Config {
        hostname: None,
        ..test_config()
    };
    assert!(print_config(&mut buf, &config).is_ok());
    assert!(String::from_utf8_lossy(&buf).contains("<not detected>"));
}

#[test]
fn print_config_renders_all_fields() {
    let mut buf = Vec::new();
    let config = Config {
        pipeline: Pipeline::Default {
            update: false,
            diff: true,
        },

        repo: String::from("~/.dotfiles"),
        hostname: Some(String::from("nixos")),
        keep: 10,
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
    };
    assert!(print_config(&mut buf, &config).is_ok());
    let s = String::from_utf8_lossy(&buf);
    assert!(s.contains("repo"));
    assert!(s.contains("hostname"));
    assert!(s.contains("keep"));
    assert!(s.contains("update"));
    assert!(s.contains("diff"));
}

#[test]
fn print_config_last_field_has_trailing_newline() {
    let mut buf = Vec::new();
    let config = test_config();
    assert!(print_config(&mut buf, &config).is_ok());
    let s = String::from_utf8_lossy(&buf);
    assert!(s.ends_with('\n'));
}

#[test]
fn print_config_shows_dry_run_when_enabled() {
    let mut buf = Vec::new();
    let config = Config {
        dry_run: true,
        ..test_config()
    };
    assert!(print_config(&mut buf, &config).is_ok());
    assert!(String::from_utf8_lossy(&buf).contains("dry-run"));
}

#[test]
fn print_config_reports_enabled_rom() {
    let mut buf = Vec::new();
    assert!(print_config(&mut buf, &test_config()).is_ok());
    let rendered = String::from_utf8_lossy(&buf);
    assert!(rendered.contains("rom"));
    assert!(rendered.contains("true"));
}

#[test]
fn print_config_reports_rom_setting() {
    for (rom, expected) in [(true, "true"), (false, "false")] {
        let mut buf = Vec::new();
        let config = Config {
            rom,
            ..test_config()
        };
        assert!(print_config(&mut buf, &config).is_ok());
        let rendered = String::from_utf8_lossy(&buf);
        assert!(rendered.contains("rom"));
        assert!(rendered.contains(expected));
    }
}

#[test]
fn print_config_omits_dry_run_when_disabled() {
    let mut buf = Vec::new();
    assert!(print_config(&mut buf, &test_config()).is_ok());
    assert!(!String::from_utf8_lossy(&buf).contains("dry-run"));
}

#[test]
fn print_config_shows_the_update_command() {
    let mut buf = Vec::new();
    let config = Config {
        update_command: Some(vec![String::from("tack"), String::from("update")]),
        ..test_config()
    };
    assert!(print_config(&mut buf, &config).is_ok());
    let rendered = String::from_utf8_lossy(&buf);
    assert!(rendered.contains("update-command"));
    assert!(rendered.contains("tack update"));
}

#[test]
fn print_config_omits_the_update_command_by_default() {
    let mut buf = Vec::new();
    assert!(print_config(&mut buf, &test_config()).is_ok());
    assert!(!String::from_utf8_lossy(&buf).contains("update-command"));
}

#[test]
fn print_config_shows_parallelism_caps() {
    let mut buf = Vec::new();
    let config = Config {
        jobs: Some(2),
        cores: Some(4),
        ..test_config()
    };
    assert!(print_config(&mut buf, &config).is_ok());
    let s = String::from_utf8_lossy(&buf);
    assert!(s.contains("jobs"));
    assert!(s.contains("cores"));
}

#[test]
fn print_config_omits_parallelism_caps_when_unset() {
    let mut buf = Vec::new();
    assert!(print_config(&mut buf, &test_config()).is_ok());
    let s = String::from_utf8_lossy(&buf);
    assert!(!s.contains("jobs"));
    assert!(!s.contains("cores"));
}

#[test]
fn print_config_error_propagation() {
    // fail_after 1: the single write fails.
    let mut writer = CountingWriter {
        fail_after: 1,
        count: 0,
    };
    assert!(print_config(&mut writer, &test_config()).is_err());
}

#[test]
fn print_config_writes_the_summary_in_one_write() {
    // fail_after 2: the first write succeeds, a second one would fail.
    let mut writer = CountingWriter {
        fail_after: 2,
        count: 0,
    };
    assert!(print_config(&mut writer, &test_config()).is_ok());
}

#[test]
fn print_config_block_is_separated_from_following_title_by_blank_line() {
    let mut buf = Vec::new();
    let config = test_config();
    assert!(print_config(&mut buf, &config).is_ok());
    assert!(print_title(&mut buf, "Git Pull").is_ok());
    let s = String::from_utf8_lossy(&buf);
    let separator = format!("{}\n{}\n", ansi::RESET, ansi::BLUE);
    assert!(s.contains(&separator));
}

struct CountingWriter {
    fail_after: usize,
    count: usize,
}

impl Write for CountingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.count += 1;
        if self.count >= self.fail_after {
            Err(io::Error::other("fail"))
        } else {
            Ok(buf.len())
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// ------------------------------------------------------------------
// TerminalIo — thin glue layer
// ------------------------------------------------------------------

#[test]
fn terminal_io_title_does_not_panic() {
    terminal().title("Test").expect("title");
}

#[test]
fn terminal_io_success_does_not_panic() {
    terminal().success("ok").expect("success");
}

#[test]
fn terminal_io_config_does_not_panic() {
    terminal().config(&test_config()).expect("config");
}

#[test]
fn terminal_io_output_does_not_panic() {
    terminal().output("raw\n").expect("output");
}

#[test]
fn terminal_io_progress_writes_on_a_tty() {
    let io = terminal_with_osc();
    io.progress(State::Working, "Working").expect("progress");
    // Stop the bar so the keep-alive thread joins before the test ends.
    io.progress(State::Done, "Done").expect("progress");
}

#[test]
fn terminal_io_progress_drives_the_bar_for_every_state() {
    let io = terminal_with_osc();
    for state in [
        State::Working,
        State::BlockedPermission,
        State::Working,
        State::BlockedAuth,
        State::Working,
        State::Done,
        State::Failed,
        State::Idle,
    ] {
        io.progress(state, "state").expect("progress");
    }
}

#[test]
fn terminal_io_progress_is_silent_off_a_tty() {
    terminal()
        .progress(State::Working, "Working")
        .expect("progress");
}

#[test]
fn terminal_io_progress_is_silent_on_a_tty_dry_run() {
    TerminalIo::detect(Palette::COLOR, true, true)
        .progress(State::BlockedPermission, "Waiting")
        .expect("progress");
}

#[test]
fn status_enabled_requires_a_tty_and_no_dry_run() {
    assert!(status_enabled(true, false, None));
    assert!(!status_enabled(false, false, None));
    assert!(!status_enabled(true, true, None));
    assert!(!status_enabled(false, true, None));
    assert!(!status_enabled(true, false, Some("dumb")));
    assert!(status_enabled(true, false, Some("xterm-256color")));
}

#[test]
fn write_line_writes_text_with_newline() {
    let mut buf = Vec::new();
    assert!(write_line(&mut buf, "plain").is_ok());
    assert_eq!(buf, b"plain\n");
}

#[test]
fn write_line_error_propagation() {
    let mut writer = crate::test_support::FailingWriter;
    assert!(write_line(&mut writer, "plain").is_err());
}

#[test]
fn write_raw_writes_text_verbatim() {
    let mut buf = Vec::new();
    assert!(write_raw(&mut buf, "raw").is_ok());
    assert_eq!(buf, b"raw");
}

#[test]
fn write_raw_error_propagation() {
    let mut writer = crate::test_support::FailingWriter;
    assert!(write_raw(&mut writer, "raw").is_err());
}
