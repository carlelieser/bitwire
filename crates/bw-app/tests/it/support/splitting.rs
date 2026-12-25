use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Settings, Tuning};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, Retry};
use bw_testkit::fakes::MemoryState;

use super::{BLOCK, Break, Setup, URL, settings};

pub const MIDWAY: u64 = BLOCK + BLOCK / 2;
pub const CHUNK: u64 = 4 * 1024;

pub fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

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
