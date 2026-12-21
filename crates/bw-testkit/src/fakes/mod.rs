//! In-memory adapters for the v0.1 ports. Deterministic, no I/O.

mod clock;
mod events;
mod manual_clock;
mod net_env;
mod protocol;
mod resolver;
mod state;
mod storage;
mod verify;

pub use clock::FakeClock;
pub use events::RecordingSink;
pub use manual_clock::{ManualClock, Sleeper};
pub use net_env::FakeNetEnv;
pub use protocol::MemoryProtocol;
pub use resolver::StaticResolver;
pub use state::MemoryState;
pub use storage::MemoryStorage;
pub use verify::{FNV1A_64, FnvVerifier};
