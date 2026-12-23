//! A job split over four connections whose last block waits, so a test
//! can break a connection and see what the job logs.

use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Settings, Tuning};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, Retry};
use bw_testkit::fakes::MemoryState;

use super::{BLOCK, Break, Setup, URL, settings};

/// Halfway through the second block.
pub const MIDWAY: u64 = BLOCK + BLOCK / 2;
/// The gated protocol's chunk size.
pub const CHUNK: u64 = 4 * 1024;

pub fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

/// Four connections over single-block ranges; the last block's stream
/// waits before its last chunk, and checkpoints come only as a transfer
/// stops or ends.
pub fn splitting_setup(state: Arc<MemoryState>) -> Setup {
    Setup {
        state,
        settings: Settings {
            connections_per_job: 4,
            min_segment: BLOCK,
            checkpoint_interval: Duration::from_secs(86_400),
            tuning: Tuning {
                slow_for: Duration::MAX,
                endgame_permille: 0,
                ..Tuning::default()
            },
            ..settings()
        },
        ..Setup::default()
    }
}

pub fn reset() -> Break {
    let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "reset");
    Break {
        offset: MIDWAY,
        times: 1,
        failure,
    }
}
