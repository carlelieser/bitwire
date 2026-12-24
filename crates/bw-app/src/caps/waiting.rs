//! Which cap a request waits for, so a probe that gives up can say which
//! limit stayed full (ARCHITECTURE §9.3, `connections_in_use`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::api::ConnectionLimit;

/// The cap a request waits for now: the host's until it holds a place
/// there, then the global one.
#[derive(Clone, Default)]
pub(crate) struct Waiting {
    is_global: Arc<AtomicBool>,
}

impl Waiting {
    pub fn limit(&self) -> ConnectionLimit {
        if self.is_global.load(Ordering::SeqCst) {
            ConnectionLimit::Global
        } else {
            ConnectionLimit::Host
        }
    }

    pub(super) fn wait_for(&self, limit: ConnectionLimit) {
        let is_global = limit == ConnectionLimit::Global;
        self.is_global.store(is_global, Ordering::SeqCst);
    }
}
