//! Individual steps of the update pipeline.

pub(crate) mod cleanup;
pub(crate) mod diff;
pub(crate) mod flake;
pub(crate) mod pull;
pub(crate) mod rebuild;
pub(crate) mod rollback;
pub(crate) mod stage;
