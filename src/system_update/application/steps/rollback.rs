use crate::domain::config::Config;
use crate::domain::error::Error;
use crate::system_update::application::elevated::run_elevated;
use crate::system_update::ports::nix::Nix;
use crate::system_update::ports::user_io::UserIo;

/// Switch the system back to a previous generation.
pub(crate) fn run(config: &Config, nix: &dyn Nix, ui: &dyn UserIo) -> Result<(), Error> {
    ui.title("NixOS Rollback")?;
    let options = config.rebuild_options();
    let generation = nix.rollback_target(config.rollback())?;
    if options.diff {
        ui.output(&nix.diff_system(&generation, options.diff_full)?)?;
    }
    run_elevated(
        nix,
        ui,
        config.dry_run,
        "Rolling back the system",
        &mut || nix.rollback(&generation, &options),
    )
}
