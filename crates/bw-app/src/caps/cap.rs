//! One cap: a semaphore whose size can change while its permits are out.

use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// A semaphore whose size can change while permits are out.
pub(super) struct Cap {
    permits: Arc<Semaphore>,
    sizing: Mutex<Sizing>,
}

struct Sizing {
    limit: usize,
    /// Permits to drop as they return, after a limit fell below what was out.
    owed: usize,
}

/// One place under a [`Cap`]; dropping it frees the place, or retires it
/// when the cap shrank meanwhile.
pub(super) struct Place {
    cap: Arc<Cap>,
    permit: Option<OwnedSemaphorePermit>,
}

impl Cap {
    pub fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            permits: Arc::new(Semaphore::new(limit)),
            sizing: Mutex::new(Sizing { limit, owed: 0 }),
        })
    }

    pub fn resize(&self, limit: usize) {
        let mut sizing = self.sizing.lock().expect("cap sizing lock");
        if limit >= sizing.limit {
            let growth = limit - sizing.limit;
            let cancelled = growth.min(sizing.owed);
            sizing.owed -= cancelled;
            self.permits.add_permits(growth - cancelled);
        } else {
            let shrink = sizing.limit - limit;
            sizing.owed += shrink - self.permits.forget_permits(shrink);
        }
        sizing.limit = limit;
    }

    pub fn try_acquire(self: &Arc<Self>) -> Option<Place> {
        let permit = Arc::clone(&self.permits).try_acquire_owned().ok()?;
        Some(self.place(permit))
    }

    pub async fn acquire(self: Arc<Self>) -> Place {
        let permit = Arc::clone(&self.permits)
            .acquire_owned()
            .await
            .expect("a cap is never closed");
        self.place(permit)
    }

    fn place(self: &Arc<Self>, permit: OwnedSemaphorePermit) -> Place {
        Place {
            cap: Arc::clone(self),
            permit: Some(permit),
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut sizing = self.cap.sizing.lock().expect("cap sizing lock");
        let Some(permit) = self.permit.take() else {
            return;
        };
        if sizing.owed > 0 {
            sizing.owed -= 1;
            permit.forget();
        }
    }
}
