use crate::domain::config::Config;
use crate::domain::error::Error;
use crate::system_update::application::elevated::run_elevated;
use crate::system_update::ports::nix::Nix;
use crate::system_update::ports::user_io::UserIo;

/// Delete old generations (keeping `config.keep`) and free unreferenced paths.
pub(crate) fn run(config: &Config, nix: &dyn Nix, ui: &dyn UserIo) -> Result<(), Error> {
    ui.title("Nix Cleanup")?;
    run_elevated(
        nix,
        ui,
        config.dry_run,
        "Cleaning up old generations",
        &mut || {
            nix.prune(config.keep)?;
            if let Some(days) = config.keep_since() {
                nix.prune_older(days)?;
            }
            nix.collect_garbage()
        },
    )
}
