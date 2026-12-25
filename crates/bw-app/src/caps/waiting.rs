use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::api::ConnectionLimit;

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
