use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::domain::config::Rollback;
use crate::domain::error::Error;

/// The running system, which a rebuild replaces.
const CURRENT_SYSTEM: &str = "/run/current-system";

/// The closure diff between the running system and `new`.
pub(super) fn system_diff(new: &str, full: bool) -> Result<String, Error> {
    diff_paths(Path::new(CURRENT_SYSTEM), Path::new(new), full)
}

/// Render the closure diff between the two newest system generations in `dir`.
///
/// Both generations are snapshotted from the local store database, so the diff
/// describes what the last switch changed instead of a slice of
/// `nix profile diff-closures` output. `full` also lists the packages `dix`
/// hides by default.
pub(super) fn closure_diff(dir: &Path, full: bool) -> Result<String, Error> {
    let (old, new) = newest_generations(dir)?;
    diff_paths(&old, &new, full)
}

/// Snapshot both paths from the local store and render their diff.
fn diff_paths(old: &Path, new: &Path, full: bool) -> Result<String, Error> {
    let store = dix::Store::open();
    let old = store
        .query_snapshot_document(old)
        .map_err(|_| Error::DiffFailed)?;
    let new = store
        .query_snapshot_document(new)
        .map_err(|_| Error::DiffFailed)?;
    let report = dix::diff_store_snapshots(&old.snapshot, &new.snapshot);
    Ok(render(&old.path, &new.path, &report, full))
}

/// The store path a rollback targets: the previous generation, or `--rollback-to`.
pub(super) fn rollback_target(dir: &Path, target: Rollback) -> Result<String, Error> {
    let candidate = match target {
        Rollback::Previous => {
            let current = std::fs::read_link(dir.join("system")).map_err(Error::Io)?;
            let current = current
                .file_name()
                .and_then(generation_number)
                .ok_or(Error::RollbackFailed)?;
            (1..current)
                .rev()
                .map(|number| dir.join(format!("system-{number}-link")))
                .find(|candidate| candidate.exists())
                .ok_or(Error::RollbackFailed)?
        }
        Rollback::To(number) => {
            let candidate = dir.join(format!("system-{number}-link"));
            if !candidate.exists() {
                return Err(Error::RollbackFailed);
            }
            candidate
        }
        Rollback::No => return Err(Error::RollbackFailed),
    };
    Ok(candidate.to_string_lossy().into_owned())
}

/// The two newest `system-<n>-link` entries in `dir`, oldest first.
///
/// `system` always points at the newest generation, so the previous one is
/// the highest numbered link below it; gaps from deleted generations are
/// skipped instead of assumed.
fn newest_generations(dir: &Path) -> Result<(PathBuf, PathBuf), Error> {
    let current = std::fs::read_link(dir.join("system")).map_err(Error::Io)?;
    let newest = current
        .file_name()
        .and_then(generation_number)
        .ok_or(Error::DiffFailed)?;
    let old = (1..newest)
        .rev()
        .map(|number| dir.join(format!("system-{number}-link")))
        .find(|candidate| candidate.exists())
        .ok_or(Error::DiffFailed)?;
    Ok((old, dir.join(&current)))
}

/// The generation counter in a `system-<n>-link` name.
fn generation_number(name: &std::ffi::OsStr) -> Option<u64> {
    name.to_str()?
        .strip_prefix("system-")?
        .strip_suffix("-link")?
        .parse()
        .ok()
}

/// The report with `<<<`/`>>>` headers naming the compared generations.
fn render(
    old: &dix::StorePath,
    new: &dix::StorePath,
    report: &dix::DiffReport,
    full: bool,
) -> String {
    use yansi::Paint as _;

    let mut out = String::new();
    // Only `fmt::Write` into a `String`, which cannot fail.
    writeln!(&mut out, "{} {}", "<<<".bold(), old.as_str())
        .expect("writing to a String cannot fail");
    writeln!(&mut out, "{} {}", ">>>".bold(), new.as_str())
        .expect("writing to a String cannot fail");
    let options = dix::RenderOptions {
        full,
        ..dix::RenderOptions::default()
    };
    let hidden =
        dix::write_diff_report(&mut out, report, options).expect("writing to a String cannot fail");
    if hidden > 0 {
        out.push_str(&hidden_note(hidden));
    }
    out
}

/// The note `dix` writes for the packages it hides, spelled for rx's flag.
fn hidden_note(hidden: usize) -> String {
    use yansi::Paint as _;

    let hint = "(--diff=full to show)".dim();
    format!("\n{}: {} hidden {hint}\n", "NOTE".bold(), hidden.yellow())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::system_update::adapters::nix::NixCli;
    use crate::system_update::ports::nix::Nix as _;
    use crate::test_support::StubRunner;
    use std::os::unix::fs::symlink;

    /// A store path that exists wherever the closure diff can run.
    ///
    /// The `nix` binary on `PATH` gives one without hardcoding a hash; dix
    /// wants the store path itself, not a file inside it.
    pub(super) fn store_path() -> PathBuf {
        let path = std::env::var_os("PATH").expect("PATH is set");
        let binary = std::env::split_paths(&path)
            .map(|dir| dir.join("nix"))
            .find(|candidate| candidate.exists())
            .expect("nix on PATH: the closure diff reads the local store");
        let binary = binary.canonicalize().expect("resolve the nix binary");
        let store = binary
            .ancestors()
            .find(|path| path.parent() == Some(Path::new("/nix/store")))
            .expect("the nix binary lives in a store path");
        store.to_path_buf()
    }

    /// A profiles directory with the links `numbers`, pointing at the store.
    ///
    /// `system` points at the highest one, as NixOS keeps it.
    pub(in crate::system_update::adapters::nix) fn profiles_dir(
        name: &str,
        numbers: &[u32],
    ) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rx-profiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temporary profiles directory");
        for number in numbers {
            symlink(store_path(), dir.join(format!("system-{number}-link")))
                .expect("point the generation link at a store path");
        }
        let newest = numbers
            .iter()
            .max()
            .expect("the fixture needs a generation");
        symlink(format!("system-{newest}-link"), dir.join("system"))
            .expect("point the system profile at the newest generation");
        dir
    }

    #[test]
    fn generation_number_parses_the_counter() {
        assert_eq!(
            generation_number(std::ffi::OsStr::new("system-42-link")),
            Some(42)
        );
    }

    #[test]
    fn generation_number_rejects_other_names() {
        assert_eq!(
            generation_number(std::ffi::OsStr::new("home-manager-link")),
            None
        );
    }

    #[test]
    fn generation_number_rejects_a_non_utf8_name() {
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(
            generation_number(std::ffi::OsStr::from_bytes(b"system-\xff-link")),
            None
        );
    }

    #[test]
    fn generation_number_rejects_a_name_without_the_suffix() {
        assert_eq!(generation_number(std::ffi::OsStr::new("system-1")), None);
    }

    #[test]
    fn generation_number_rejects_a_non_numeric_counter() {
        assert_eq!(
            generation_number(std::ffi::OsStr::new("system-x-link")),
            None
        );
    }

    #[test]
    fn newest_generations_skips_a_deleted_generation() {
        let dir = profiles_dir("gap", &[1, 5]);
        let (old, new) = newest_generations(&dir).expect("two newest generations");
        assert_eq!(old, dir.join("system-1-link"));
        assert_eq!(new, dir.join("system-5-link"));
    }

    #[test]
    fn newest_generations_rejects_a_profile_that_is_not_a_generation() {
        let dir = profiles_dir("notlink", &[1]);
        std::fs::remove_file(dir.join("system")).expect("drop the profile link");
        symlink("system-1", dir.join("system")).expect("point at a non-generation name");
        assert_eq!(
            newest_generations(&dir)
                .expect_err("a non-generation profile cannot be diffed")
                .to_string(),
            "Failed to compute closure diff"
        );
    }

    #[test]
    fn newest_generations_requires_two_entries() {
        let dir = profiles_dir("single", &[1]);
        assert_eq!(
            newest_generations(&dir)
                .expect_err("a single generation cannot be diffed")
                .to_string(),
            "Failed to compute closure diff"
        );
    }

    #[test]
    fn newest_generations_reports_a_missing_directory() {
        assert!(newest_generations(Path::new("/nonexistent/rx-profiles")).is_err());
    }

    #[test]
    fn closure_diff_compares_the_two_newest_generations() {
        let dir = profiles_dir("diff", &[1, 2]);
        let rendered = closure_diff(&dir, false).expect("closure diff");
        // yansi styles the headers, so the text around them is asserted apart.
        assert!(rendered.contains("<<<"), "{rendered}");
        assert!(rendered.contains(">>>"), "{rendered}");
        assert!(rendered.contains("/nix/store/"), "{rendered}");
    }

    #[test]
    fn closure_diff_reports_a_store_error() {
        let dir = profiles_dir("broken", &[1, 2]);
        std::fs::remove_file(dir.join("system-1-link")).expect("drop the older link");
        std::fs::write(dir.join("system-1-link"), "").expect("write a bogus generation");
        assert_eq!(
            closure_diff(&dir, false)
                .expect_err("a regular file is not a store path")
                .to_string(),
            "Failed to compute closure diff"
        );
    }

    #[test]
    fn closure_diff_reports_a_store_error_for_the_new_generation() {
        let dir = profiles_dir("half", &[1, 2]);
        std::fs::remove_file(dir.join("system-2-link")).expect("drop the newest link");
        std::fs::write(dir.join("system-2-link"), "").expect("write a bogus generation");
        assert_eq!(
            closure_diff(&dir, false)
                .expect_err("the newest generation is not a store path")
                .to_string(),
            "Failed to compute closure diff"
        );
    }

    #[test]
    fn rollback_target_previous_generation() {
        let dir = profiles_dir("rollback-previous", &[1, 2, 3]);
        assert_eq!(
            rollback_target(&dir, Rollback::Previous).expect("previous generation"),
            dir.join("system-2-link").to_string_lossy()
        );
    }

    #[test]
    fn rollback_target_explicit_generation() {
        let dir = profiles_dir("rollback-explicit", &[1, 2, 3]);
        assert_eq!(
            rollback_target(&dir, Rollback::To(1)).expect("generation 1"),
            dir.join("system-1-link").to_string_lossy()
        );
    }

    #[test]
    fn rollback_target_rejects_a_missing_generation() {
        let dir = profiles_dir("rollback-missing", &[1]);
        assert_eq!(
            rollback_target(&dir, Rollback::To(9))
                .expect_err("missing generation")
                .to_string(),
            "Failed to roll back the system"
        );
    }

    #[test]
    fn rollback_target_requires_a_generation_to_roll_back_to() {
        let dir = profiles_dir("rollback-none", &[1, 2]);
        assert_eq!(
            rollback_target(&dir, Rollback::No)
                .expect_err("no rollback requested")
                .to_string(),
            "Failed to roll back the system"
        );
    }

    #[test]
    fn rollback_target_requires_a_previous_generation() {
        let dir = profiles_dir("rollback-first", &[1]);
        assert_eq!(
            rollback_target(&dir, Rollback::Previous)
                .expect_err("the first generation has no previous one")
                .to_string(),
            "Failed to roll back the system"
        );
    }

    #[test]
    fn rollback_target_reports_a_missing_profile_link() {
        let dir = std::env::temp_dir().join(format!("rx-rollback-broken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the profiles directory");
        assert!(rollback_target(&dir, Rollback::Previous).is_err());
    }

    #[test]
    fn rollback_target_rejects_a_profile_that_is_not_a_generation() {
        let dir = profiles_dir("rollback-bogus", &[1]);
        std::fs::remove_file(dir.join("system")).expect("drop the profile link");
        std::os::unix::fs::symlink("system-1", dir.join("system"))
            .expect("point at a non-generation name");
        assert!(rollback_target(&dir, Rollback::Previous).is_err());
    }

    #[test]
    fn render_notes_the_package_changes_it_hides() {
        // Same name, different hash, size delta under the 1 MiB threshold: dix
        // renders the sizes but hides the package line.
        let (old, new) = hidden_pair();
        let report = dix::diff_store_snapshots(&old.snapshot, &new.snapshot);
        let rendered = render(&old.path, &new.path, &report, false);
        assert!(rendered.contains("hidden"), "{rendered}");
        assert!(rendered.contains("--diff=full to show"), "{rendered}");
    }

    #[test]
    fn render_shows_every_package_in_full_mode() {
        let (old, new) = hidden_pair();
        let report = dix::diff_store_snapshots(&old.snapshot, &new.snapshot);
        let rendered = render(&old.path, &new.path, &report, true);
        assert!(!rendered.contains("hidden"), "{rendered}");
        assert!(rendered.contains("source"), "{rendered}");
    }

    fn hidden_pair() -> (dix::SnapshotDocument, dix::SnapshotDocument) {
        (
            snapshot(&store_package("0123456789abcdef0123456789abcdef"), 100),
            snapshot(&store_package("fedcba9876543210fedcba9876543210"), 9_000),
        )
    }

    fn store_package(hash: &str) -> dix::StorePath {
        dix::StorePath::try_from(format!("/nix/store/{hash}-source"))
            .expect("a well-formed store path")
    }

    fn snapshot(path: &dix::StorePath, nar_size: i64) -> dix::SnapshotDocument {
        dix::SnapshotDocument {
            path: path.clone(),
            snapshot: dix::StoreSnapshot {
                closure: vec![dix::StorePathInfo {
                    path: path.clone(),
                    nar_size: dix::Size::from_bytes(nar_size),
                }],
                selected: vec![path.clone()],
            },
        }
    }

    #[test]
    fn adapter_renders_the_profile_diff() {
        let dir = profiles_dir("adapter", &[1, 2]);
        let runner = StubRunner::new();
        let nix = NixCli::with_profiles(&runner, dir);
        assert!(
            nix.diff_closures(false)
                .expect("closure diff through the adapter")
                .contains("/nix/store/")
        );
    }
}
