//! One cap: a semaphore whose size can change while its permits are out,
//! with the jobs that hold and want its places.

use std::sync::{Arc, Mutex};

use bw_core::ids::JobId;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::shares::{Claim, Shares};
use crate::version::Changes;

/// A semaphore whose size can change while permits are out.
pub(super) struct Cap {
    permits: Arc<Semaphore>,
    sizing: Mutex<Sizing>,
    shares: Arc<Shares>,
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
    /// The job whose connection holds it, once its permit is whole: a
    /// place taken under one cap while the request waits for the other
    /// counts for no job, so the wait itself holds no job back. A probe's
    /// place is no job's.
    owner: Option<JobId>,
}

impl Cap {
    pub fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            permits: Arc::new(Semaphore::new(limit)),
            sizing: Mutex::new(Sizing { limit, owed: 0 }),
            shares: Arc::default(),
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

    /// Waits in line for a place.
    pub async fn acquire(self: Arc<Self>) -> Place {
        let permit = Arc::clone(&self.permits)
            .acquire_owned()
            .await
            .expect("a cap is never closed");
        self.place(permit)
    }

    pub fn claim(&self, job: JobId) -> Claim {
        self.shares.claim(job)
    }

    pub fn changes(&self) -> Changes {
        self.shares.changes()
    }

    /// Whether `job` takes no more places, nor keeps more than `keeping`
    /// (see [`Shares::is_held_back`]).
    pub fn is_held_back(&self, job: JobId, keeping: usize) -> bool {
        let free = self.permits.available_permits();
        self.shares.is_held_back(job, free, keeping)
    }

    fn place(self: &Arc<Self>, permit: OwnedSemaphorePermit) -> Place {
        Place {
            cap: Arc::clone(self),
            permit: Some(permit),
            owner: None,
        }
    }
}

impl Place {
    /// The place, unless its cap was lowered since it was granted and
    /// still has more out than its limit: then the place is retired.
    pub fn unless_owed(mut self) -> Option<Self> {
        let mut sizing = self.cap.sizing.lock().expect("cap sizing lock");
        if sizing.owed == 0 {
            drop(sizing);
            return Some(self);
        }
        sizing.owed -= 1;
        if let Some(permit) = self.permit.take() {
            permit.forget();
        }
        None
    }

    /// Counts the place as `job`'s from now until it is dropped.
    pub fn own(&mut self, job: JobId) {
        self.cap.shares.took(job);
        self.owner = Some(job);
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
        drop(sizing);
        if let Some(job) = self.owner {
            self.cap.shares.returned(job);
        }
    }
}
