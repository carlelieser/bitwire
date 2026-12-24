use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::ports::NetEnvPort;

/// A network that is up and unmetered until a test says otherwise.
#[derive(Debug)]
pub struct FakeNetEnv {
    is_online: AtomicBool,
    is_metered: AtomicBool,
}

impl Default for FakeNetEnv {
    fn default() -> Self {
        Self {
            is_online: AtomicBool::new(true),
            is_metered: AtomicBool::new(false),
        }
    }
}

impl FakeNetEnv {
    pub fn set_online(&self, is_online: bool) {
        self.is_online.store(is_online, Ordering::SeqCst);
    }

    pub fn set_metered(&self, is_metered: bool) {
        self.is_metered.store(is_metered, Ordering::SeqCst);
    }
}

impl NetEnvPort for FakeNetEnv {
    fn is_online(&self) -> bool {
        self.is_online.load(Ordering::SeqCst)
    }

    fn is_metered(&self) -> bool {
        self.is_metered.load(Ordering::SeqCst)
    }
}
