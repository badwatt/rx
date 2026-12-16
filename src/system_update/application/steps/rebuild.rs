use crate::domain::config::Config;
use crate::domain::error::Error;
use crate::system_update::application::elevated::run_elevated;
use crate::system_update::ports::nix::{Activation, Nix};
use crate::system_update::ports::user_io::UserIo;
use crate::terminal::osc::State;

/// Build and switch the NixOS system for `hostname`.
///
/// The build runs as the user and only the activation elevates, so the sudo
/// prompt sits next to the work it protects instead of in front of a long
/// build.
pub(crate) fn run(
    config: &Config,
    hostname: &str,
    nix: &dyn Nix,
    ui: &dyn UserIo,
) -> Result<(), Error> {
    ui.title("NixOS Rebuild")?;
    let options = config.rebuild_options();
    ui.progress(State::Working, "Rebuilding the system")?;
    let toplevel = nix.build_system(&config.repo, hostname, &options)?;
    if options.diff {
        ui.output(&nix.diff_system(&toplevel, options.diff_full)?)?;
    }
    let mut activation = None;
    run_elevated(
        nix,
        ui,
        config.dry_run,
        "Activating the configuration",
        &mut || {
            activation = Some(nix.activate(&toplevel, &options)?);
            Ok(())
        },
    )?;
    if activation == Some(Activation::FailedButBooted) {
        ui.output("Activation failed; added the generation to the bootloader anyway.\n")?;
    }
    Ok(())
}
