use crate::domain::config::Config;
use crate::domain::error::Error;
use crate::system_update::application::elevated::run_elevated;
use crate::system_update::ports::nix::Nix;
use crate::system_update::ports::user_io::UserIo;

/// Rebuild and switch the NixOS system for `hostname`.
pub(crate) fn run(
    config: &Config,
    hostname: &str,
    nix: &dyn Nix,
    ui: &dyn UserIo,
) -> Result<(), Error> {
    ui.title("NixOS Rebuild")?;
    run_elevated(
        nix,
        ui,
        config.dry_run,
        "Rebuilding the system",
        &mut || nix.rebuild(&config.repo, hostname, config.rebuild_options(), config.rom),
    )
}
