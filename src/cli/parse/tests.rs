use super::*;

fn args(from: &[&str]) -> Vec<String> {
    from.iter().copied().map(str::to_string).collect()
}

// ------------------------------------------------------------------
// early-return paths
// ------------------------------------------------------------------

#[test]
fn parse_no_args_yields_defaults() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx"]), &mut buf),
        Intent::Run(Box::new(default_config()))
    );
}

#[test]
fn parse_help_flag_returns_help() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-h"]), &mut buf), Intent::Help);
}

#[test]
fn parse_help_word_returns_help() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "help"]), &mut buf), Intent::Help);
}

#[test]
fn parse_version_flag_returns_version() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-v"]), &mut buf), Intent::Version);
}

#[test]
fn parse_version_word_returns_version() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "version"]), &mut buf), Intent::Version);
}

#[test]
fn parse_unknown_argument_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "unknown"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("Unknown argument"));
}

// ------------------------------------------------------------------
// value flags
// ------------------------------------------------------------------

#[test]
fn parse_r_missing_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-r"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_n_missing_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-n"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_k_non_numeric_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "-k", "abc"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("not numeric"));
}

#[test]
fn parse_k_zero_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-k", "0"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 255"));
}

#[test]
fn parse_j_flag_sets_jobs() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.jobs = Some(2);
    assert_eq!(
        parse(&args(&["rx", "-j", "2"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_c_flag_sets_cores() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.cores = Some(4);
    assert_eq!(
        parse(&args(&["rx", "-c", "4"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_jobs_long_sets_jobs() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.jobs = Some(3);
    assert_eq!(
        parse(&args(&["rx", "--jobs", "3"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_cores_long_sets_cores() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.cores = Some(5);
    assert_eq!(
        parse(&args(&["rx", "--cores", "5"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_jobs_zero_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-j", "0"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 65535"));
}

#[test]
fn parse_jobs_non_numeric_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--jobs", "abc"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("not numeric"));
}

#[test]
fn parse_cores_zero_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--cores", "0"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 65535"));
}

#[test]
fn parse_r_with_value_sets_repo() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.repo = String::from("/path/to/repo");
    assert_eq!(
        parse(&args(&["rx", "-r", "/path/to/repo"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_n_with_value_sets_hostname() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.hostname = Some(String::from("myhost"));
    assert_eq!(
        parse(&args(&["rx", "-n", "myhost"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_k_with_value_sets_keep() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.keep = 5;
    assert_eq!(
        parse(&args(&["rx", "-k", "5"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

// ------------------------------------------------------------------
// boolean flags
// ------------------------------------------------------------------

#[test]
fn parse_d_flag_sets_diff() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_diff(true);
    assert_eq!(
        parse(&args(&["rx", "-d"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_u_flag_sets_update() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_update(true);
    assert_eq!(
        parse(&args(&["rx", "-u"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_y_flag_sets_yes() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.yes = true;
    assert_eq!(
        parse(&args(&["rx", "-y"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_d_and_u_together() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_update(true);
    expected.set_diff(true);
    assert_eq!(
        parse(&args(&["rx", "-d", "-u"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_combined_flags_and_values() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.repo = String::from("/my/repo");
    expected.hostname = Some(String::from("myhost"));
    expected.keep = 3;
    expected.set_update(true);
    expected.set_diff(true);
    assert_eq!(
        parse(
            &args(&[
                "rx", "-d", "-u", "-r", "/my/repo", "-n", "myhost", "-k", "3",
            ]),
            &mut buf,
        ),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_k_then_h_early_returns_help() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "-k", "5", "-h"]), &mut buf),
        Intent::Help
    );
}

#[test]
fn parse_unknown_flag_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-x"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("Unknown flag"));
}

#[test]
fn parse_short_value_flag_must_be_last_in_cluster() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "-rk", "/r"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("must be last"));
}

#[test]
fn parse_short_boolean_then_value_in_cluster_ok() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.yes = true;
    expected.repo = String::from("/r");
    assert_eq!(
        parse(&args(&["rx", "-yr", "/r"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_short_value_rejects_flag_like_value() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "-r", "-d"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_long_value_rejects_flag_like_value() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--repo", "--diff"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

// ------------------------------------------------------------------
// long flags
// ------------------------------------------------------------------

#[test]
fn parse_help_long_returns_help() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--help"]), &mut buf), Intent::Help);
}

#[test]
fn parse_version_long_returns_version() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--version"]), &mut buf),
        Intent::Version
    );
}

#[test]
fn parse_update_long_sets_update() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_update(true);
    assert_eq!(
        parse(&args(&["rx", "--update"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_keep_going_sets_the_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.keep_going = true;
    assert_eq!(
        parse(&args(&["rx", "--keep-going"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_fallback_repair_and_flake_config_set_their_flags() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.fallback = true;
    expected.repair = true;
    expected.flake_settings = true;
    assert_eq!(
        parse(
            &args(&["rx", "--fallback", "--repair", "--accept-flake-config"]),
            &mut buf
        ),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_builders_sets_the_specification() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.builders = Some(String::from("ssh://builder x86_64-linux"));
    assert_eq!(
        parse(
            &args(&["rx", "--builders", "ssh://builder x86_64-linux"]),
            &mut buf
        ),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_specialisation_sets_the_name() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.specialisation = Some(String::from("gaming"));
    assert_eq!(
        parse(&args(&["rx", "--specialisation", "gaming"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_specialisation_without_a_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--specialisation"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_specialisation_rejects_an_empty_name() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--specialisation", " "]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_no_specialisation_sets_the_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.no_specialisation = true;
    assert_eq!(
        parse(&args(&["rx", "--no-specialisation"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_builders_without_a_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--builders"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_builders_rejects_an_empty_specification() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--builders", " "]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_double_dash_collects_the_nix_arguments() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.extra_args = vec![
        String::from("--option"),
        String::from("x"),
        String::from("1"),
    ];
    assert_eq!(
        parse(&args(&["rx", "--", "--option", "x", "1"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_keep_since_sets_the_age() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.keep_since = Some(30);
    assert_eq!(
        parse(&args(&["rx", "--keep-since", "30d"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_keep_since_without_a_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep-since"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_keep_since_rejects_a_missing_unit() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep-since", "30"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_keep_since_rejects_zero() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep-since", "0d"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_keep_since_rejects_a_non_number() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep-since", "xd"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_rollback_targets_the_previous_generation() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.rollback = Rollback::Previous;
    assert_eq!(
        parse(&args(&["rx", "--rollback"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_rollback_to_sets_the_generation() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.rollback = Rollback::To(42);
    assert_eq!(
        parse(&args(&["rx", "--rollback-to", "42"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_rollback_to_without_a_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--rollback-to"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_rollback_to_rejects_zero() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--rollback-to", "0"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_rollback_to_rejects_a_non_number() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--rollback-to", "x"]), &mut buf),
        Intent::Invalid
    );
}

#[test]
fn parse_install_bootloader_sets_the_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.install_bootloader = true;
    assert_eq!(
        parse(&args(&["rx", "--install-bootloader"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_no_systemd_run_sets_the_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.no_systemd_run = true;
    assert_eq!(
        parse(&args(&["rx", "--no-systemd-run"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_continue_on_activation_failure_sets_the_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.continue_on_activation_failure = true;
    assert_eq!(
        parse(&args(&["rx", "--continue-on-activation-failure"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_diff_long_sets_diff() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_diff(true);
    assert_eq!(
        parse(&args(&["rx", "--diff"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_diff_full_shows_the_hidden_packages() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_diff(true);
    expected.set_diff_full(true);
    assert_eq!(
        parse(&args(&["rx", "--diff=full"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_diff_full_rejects_an_unknown_mode() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--diff=partial"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("valid: full"));
}

#[test]
fn parse_yes_long_sets_yes() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.yes = true;
    assert_eq!(
        parse(&args(&["rx", "--yes"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_dry_run_long_sets_dry_run() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.dry_run = true;
    assert_eq!(
        parse(&args(&["rx", "--dry-run"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_color_false_is_accepted() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--color=false"]), &mut buf),
        Intent::Run(Box::new(default_config()))
    );
}

#[test]
fn parse_color_rejects_other_values() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--color=always"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("true or false"));
}

#[test]
fn parse_color_without_a_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--color"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn color_is_automatic_by_default() {
    assert_eq!(color_arg(&args(&["rx"])), None);
}

#[test]
fn color_false_is_read_in_both_forms() {
    assert_eq!(color_arg(&args(&["rx", "--color=false"])), Some(false));
    assert_eq!(color_arg(&args(&["rx", "--color", "false"])), Some(false));
}

#[test]
fn color_true_forces_it() {
    assert_eq!(color_arg(&args(&["rx", "--color=true", "run"])), Some(true));
    assert_eq!(color_arg(&args(&["rx", "--color"])), None);
}

#[test]
fn color_arg_ignores_unknown_values() {
    assert_eq!(color_arg(&args(&["rx", "--color=maybe"])), None);
}

#[test]
fn the_last_color_flag_wins() {
    assert_eq!(
        color_arg(&args(&["rx", "--color=false", "--color=true"])),
        Some(true)
    );
    assert_eq!(
        color_arg(&args(&["rx", "--color=true", "--color=false"])),
        Some(false)
    );
}

#[test]
fn parse_repo_long_sets_repo() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.repo = String::from("/my/repo");
    assert_eq!(
        parse(&args(&["rx", "--repo", "/my/repo"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_hostname_long_sets_hostname() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.hostname = Some(String::from("myhost"));
    assert_eq!(
        parse(&args(&["rx", "--hostname", "myhost"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_keep_long_sets_keep() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.keep = 5;
    assert_eq!(
        parse(&args(&["rx", "--keep", "5"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_keep_long_non_numeric_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep", "abc"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("not numeric"));
}

#[test]
fn parse_keep_long_zero_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep", "0"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 255"));
}

#[test]
fn parse_repo_long_missing_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--repo"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_unknown_long_flag_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--unknown"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("Unknown flag"));
}

#[test]
fn parse_stray_argument_after_flags_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--yes", "bogus"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("Unknown argument"));
}

#[test]
fn parse_keep_overflow_reports_the_valid_range() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--keep", "300"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 255"));
}

#[test]
fn parse_jobs_overflow_reports_the_valid_range() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--jobs", "70000"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 65535"));
}

#[test]
fn parse_cores_overflow_reports_the_valid_range() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--cores", "70000"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("between 1 and 65535"));
}

#[test]
fn parse_repo_long_equals_sets_repo() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.repo = String::from("/x");
    assert_eq!(
        parse(&args(&["rx", "--repo=/x"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_value_keeps_embedded_equals_signs() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.repo = String::from("/x=a");
    assert_eq!(
        parse(&args(&["rx", "--repo=/x=a"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_value_long_equals_empty_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--repo="]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_boolean_long_with_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--yes=1"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("does not take a value"));
}

#[test]
fn parse_help_long_with_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--help=1"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("does not take a value"));
}

#[test]
fn parse_update_command_sets_it_and_enables_the_update() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_update_command(vec![String::from("tack"), String::from("update")]);
    expected.set_update(true);
    assert_eq!(
        parse(&args(&["rx", "--update-command", "tack update"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_update_command_inline_form() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_update_command(vec![String::from("tack")]);
    expected.set_update(true);
    assert_eq!(
        parse(&args(&["rx", "--update-command=tack"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_update_command_missing_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--update-command"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_update_command_blank_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--update-command", "   "]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("requires a command"));
}

#[test]
fn parse_rom_takes_a_boolean() {
    let mut buf = Vec::new();
    let off = Config {
        rom: false,
        ..default_config()
    };
    assert_eq!(
        parse(&args(&["rx", "--rom=false"]), &mut buf),
        Intent::Run(Box::new(off.clone()))
    );
    assert_eq!(
        parse(&args(&["rx", "--rom", "false"]), &mut buf),
        Intent::Run(Box::new(off))
    );
    let on = Config {
        rom: true,
        ..default_config()
    };
    assert_eq!(
        parse(&args(&["rx", "--rom=true"]), &mut buf),
        Intent::Run(Box::new(on))
    );
}

#[test]
fn parse_rom_rejects_other_values() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--rom=maybe"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("true or false"));
}

#[test]
fn parse_rom_without_a_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--rom"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_only_sets_the_step_selection() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_only(vec![Step::Pull, Step::Diff]);
    assert_eq!(
        parse(&args(&["rx", "--only", "pull,diff"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_only_wins_over_flags_given_after_it() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_only(vec![Step::Pull]);
    expected.set_diff_full(true);
    assert_eq!(
        parse(
            &args(&["rx", "--only", "pull", "-u", "--diff=full"]),
            &mut buf
        ),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_only_equals_accepts_a_single_step() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_only(vec![Step::Rebuild]);
    assert_eq!(
        parse(&args(&["rx", "--only=rebuild"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_only_unknown_step_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--only", "pull,bogus"]), &mut buf),
        Intent::Invalid
    );
    let message = String::from_utf8_lossy(&buf).into_owned();
    assert!(message.contains("Unknown step"));
    assert!(message.contains("valid: pull,flake"));
}

#[test]
fn parse_only_accepts_update_as_an_alias_for_flake() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_only(vec![Step::Flake]);
    assert_eq!(
        parse(&args(&["rx", "--only", "update"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_only_missing_value_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--only"]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_only_empty_equals_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(parse(&args(&["rx", "--only="]), &mut buf), Intent::Invalid);
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}

#[test]
fn parse_only_rejects_an_empty_item() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--only", "pull,,diff"]), &mut buf),
        Intent::Invalid
    );
    let message = String::from_utf8_lossy(&buf).into_owned();
    assert!(message.contains("Unknown step"));
    assert!(message.contains("valid: pull,flake"));
}

#[test]
fn parse_equals_value_does_not_swallow_the_next_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.repo = String::from("/x");
    expected.yes = true;
    assert_eq!(
        parse(&args(&["rx", "--repo=/x", "-y"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_only_equals_does_not_swallow_the_next_flag() {
    let mut buf = Vec::new();
    let mut expected = default_config();
    expected.set_only(vec![Step::Diff]);
    expected.yes = true;
    assert_eq!(
        parse(&args(&["rx", "--only=diff", "-y"]), &mut buf),
        Intent::Run(Box::new(expected))
    );
}

#[test]
fn parse_completions_returns_the_shell() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--completions", "bash"]), &mut buf),
        Intent::Completions(Shell::Bash)
    );
}

#[test]
fn parse_completions_equals_returns_the_shell() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--completions=zsh"]), &mut buf),
        Intent::Completions(Shell::Zsh)
    );
}

#[test]
fn parse_completions_unknown_shell_lists_the_valid_ones() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--completions", "powershell"]), &mut buf),
        Intent::Invalid
    );
    let message = String::from_utf8_lossy(&buf).into_owned();
    assert!(message.contains("Unknown shell"));
    assert!(message.contains("valid: bash,zsh,fish"));
}

#[test]
fn parse_completions_missing_shell_returns_error() {
    let mut buf = Vec::new();
    assert_eq!(
        parse(&args(&["rx", "--completions"]), &mut buf),
        Intent::Invalid
    );
    assert!(String::from_utf8_lossy(&buf).contains("requires an argument"));
}
