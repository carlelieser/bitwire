//! In-memory adapters for the ports. Deterministic, no I/O.

mod changes;
mod clock;
mod credentials;
mod events;
mod history;
mod job_match;
mod log;
mod manual_clock;
mod net_env;
mod paused_clock;
mod plugin_state;
mod protocol;
mod random;
mod resolver;
mod state;
mod storage;
mod swarm;
mod verify;
mod watched_storage;

pub use changes::Changes;
pub use clock::FakeClock;
pub use credentials::MemoryCredentials;
pub use events::RecordingSink;
pub use job_match::matches;
pub use manual_clock::{ManualClock, Sleeper};
pub use net_env::FakeNetEnv;
pub use paused_clock::PausedClock;
pub use protocol::MemoryProtocol;
pub use random::SeededRandom;
pub use resolver::StaticResolver;
pub use state::MemoryState;
pub use storage::{MemoryStorage, StorageOp};
pub use swarm::{FakeSwarm, Script, SlotNaming, Told};
pub use verify::{FNV1A_32, FNV1A_64, FnvVerifier};
pub use watched_storage::{Access, WatchedStorage};
