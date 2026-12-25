use std::collections::HashMap;

use async_trait::async_trait;
use bw_app::views::{Reading, Readings, Refused, ViewOutbound, ViewSink};
use bw_core::ids::JobId;
use bw_core::ports::RandomPort;
use tokio::sync::mpsc;

pub(super) struct Fixed(pub(super) HashMap<JobId, Reading>);

impl Readings for Fixed {
    fn reading(&self, job: JobId) -> Option<Reading> {
        self.0.get(&job).copied()
    }
}

pub(super) struct Panicking;

impl Readings for Panicking {
    fn reading(&self, _job: JobId) -> Option<Reading> {
        panic!("a reading of a broken invariant")
    }
}

pub(super) struct Even(pub(super) f64);

impl RandomPort for Even {
    fn fraction(&self) -> f64 {
        self.0
    }
}

pub(super) struct Sink(pub(super) mpsc::Sender<ViewOutbound>);

#[async_trait]
impl ViewSink for Sink {
    fn try_send(&self, message: ViewOutbound) -> Result<(), Refused> {
        self.0.try_send(message).map_err(|error| match error {
            mpsc::error::TrySendError::Full(message) => Refused::Full(Box::new(message)),
            mpsc::error::TrySendError::Closed(_) => Refused::Closed,
        })
    }

    async fn ready(&self) {
        drop(self.0.reserve().await);
    }
}
