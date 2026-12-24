//! A second start hands its arguments, with its token, to the running
//! instance over the single-instance plugin's own call on the session bus,
//! since the plugin passes on no environment. A call that is not answered in
//! time gives way to the plugin's own, without the token.

use std::time::Duration;

use async_trait::async_trait;
use bw_core::ports::ClockPort;

use super::start::BusAddress;

/// How long the running instance has to take the arguments (A-114 A4).
pub const PATIENCE: Duration = Duration::from_secs(2);

/// What a second start passes on, and to where.
pub struct Handed {
    pub address: BusAddress,
    pub argv: Vec<String>,
    /// As the plugin sends it; the running instance does not read it.
    pub cwd: String,
}

/// The plugin's method on the session bus.
#[async_trait]
pub trait SessionBus: Send + Sync {
    /// Calls `ExecuteCallback(argv, cwd)` at the handed address.
    async fn execute_callback(&self, handed: Handed) -> Result<(), String>;
}

/// Whether the running instance took the arguments within [`PATIENCE`].
pub async fn hand_over_within(bus: &dyn SessionBus, clock: &dyn ClockPort, handed: Handed) -> bool {
    // An answer ready as the time runs out is taken.
    tokio::select! {
        biased;
        answer = bus.execute_callback(handed) => answer.is_ok(),
        () = clock.sleep(PATIENCE) => false,
    }
}
