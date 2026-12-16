use crate::domain::error::Error;
use crate::system_update::ports::nix::Nix;
use crate::system_update::ports::user_io::UserIo;

/// Show the closure diff between the previous and current generation.
///
/// `full` also lists the packages `dix` hides by default.
pub(crate) fn run(nix: &dyn Nix, ui: &dyn UserIo, full: bool) -> Result<(), Error> {
    ui.title("Nix Diff")?;
    ui.output(&nix.diff_closures(full)?)?;
    Ok(())
}
