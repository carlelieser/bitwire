use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::ports::NetEnvPort;

/// A network that is up until a test takes it down.
#[derive(Debug)]
pub struct FakeNetEnv {
    is_online: AtomicBool,
}

impl Default for FakeNetEnv {
    fn default() -> Self {
        Self {
            is_online: AtomicBool::new(true),
        }
    }
}

impl FakeNetEnv {
    pub fn set_online(&self, is_online: bool) {
        self.is_online.store(is_online, Ordering::SeqCst);
    }
}

impl NetEnvPort for FakeNetEnv {
    fn is_online(&self) -> bool {
        self.is_online.load(Ordering::SeqCst)
    }
}
