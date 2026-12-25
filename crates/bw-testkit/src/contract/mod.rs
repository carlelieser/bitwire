//! Port contract suites (ARCHITECTURE §14). Every adapter of a port must
//! pass its port's suite; each `run` panics with the broken rule.
//!
//! ```ignore
//! #[tokio::test]
//! async fn fs_storage_meets_the_contract() {
//!     bw_testkit::contract::storage::run(&FsStorage::new(), dir.path()).await;
//! }
//! ```

pub mod add_keys;
pub mod by_ids;
pub mod checksums;
pub mod clock;
pub mod contexts;
pub mod counts;
pub mod credentials;
pub mod events;
pub mod find;
pub mod history;
pub mod hosts;
pub mod log;
mod plugin_kv;
mod plugin_kv_listing;
mod plugin_kv_totals;
pub mod plugins;
pub mod private;
pub mod protocol;
pub mod queues;
pub mod records;
pub mod removal_files;
pub mod removal_work;
pub mod resolver;
pub mod responses;
pub mod search;
pub mod sort;
pub mod sort_cases;
pub mod state;
pub mod storage;
pub mod swarm;
pub mod torrent_hashes;
pub mod torrents;
pub mod verify;
