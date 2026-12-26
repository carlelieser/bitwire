//! The `engine` command: `status`, `start`, `stop`, and `restart`.
//!
//! `status` and `stop` read or control the engine without starting it, so
//! they connect through a run that never spawns; `start` and `restart` start
//! it through the connector the run was given.

mod control;
mod status;

use crate::cli::{EngineCommand, GlobalArgs};
use crate::connect::Connect;
use crate::console::{Console, Printed};
use crate::failure::Failure;
use crate::output::Ctx;

pub async fn run(
    command: &EngineCommand,
    global: &GlobalArgs,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    match command {
        EngineCommand::Status => status::run(global, ctx.output.is_json, console).await,
        EngineCommand::Start => control::start(ctx.connector).await,
        EngineCommand::Stop => control::stop(global).await,
        EngineCommand::Restart => control::restart(global, ctx.connector).await,
    }
}

/// The failure of a command that found no engine running: it starts none, so
/// the engine's own "run without --no-spawn" hint would be a lie.
pub(super) fn not_running() -> Failure {
    Failure::unreachable("Bitwire engine isn't running.")
}

/// A connection failure of a command that starts no engine: one that found
/// no engine reads as [`not_running`], any other stands as it is.
pub(super) fn engine_absent(failure: Failure) -> Failure {
    if failure.is_unreachable() {
        not_running()
    } else {
        failure
    }
}
