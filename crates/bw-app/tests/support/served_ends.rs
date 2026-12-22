//! Holding the last byte of chosen responses, so a test decides which
//! response's content check ends first. [`bw_testkit::fakes::FnvVerifier`]
//! hashes on the connection's own task, so a check ends when the last byte
//! it covers is read, before any other task runs.

use std::sync::Arc;

use tokio::sync::watch;

use super::wait::{idle, within};

/// The orders in which the checks of responses from `first` and `second`
/// can end: a test that must hold in both runs once for each.
pub fn both_orders(first: u64, second: u64) -> [[u64; 2]; 2] {
    [[first, second], [second, first]]
}

/// Responses from these starts hold their last byte until released.
#[derive(Default)]
pub struct EndGates {
    gates: Vec<(u64, watch::Sender<bool>)>,
    held: Arc<watch::Sender<usize>>,
}

impl EndGates {
    pub fn at(starts: &[u64]) -> Self {
        let gates = starts.iter().map(|start| (*start, watch::Sender::new(false)));
        Self {
            gates: gates.collect(),
            held: Arc::default(),
        }
    }

    /// The gate a response from `start` waits at before its last byte.
    pub(super) fn gate(&self, start: u64) -> Option<EndGate> {
        let (_, gate) = self.gates.iter().find(|(at, _)| *at == start)?;
        Some(EndGate {
            open: gate.subscribe(),
            held: Arc::clone(&self.held),
        })
    }

    /// Waits until a response from each of `order` waits at its last byte,
    /// then lets them end in that order, each judged before the next ends.
    /// Responses from a released start end at once from then on.
    pub async fn end_in(&self, order: &[u64]) -> bool {
        let mut held = self.held.subscribe();
        let count = order.len();
        if within(held.wait_for(|held| *held >= count)).await.is_none() {
            return false;
        }
        for start in order {
            let gate = self.gates.iter().find(|(at, _)| at == start);
            gate.expect("a gated start").1.send_replace(true);
            idle().await;
        }
        true
    }
}

pub struct EndGate {
    open: watch::Receiver<bool>,
    held: Arc<watch::Sender<usize>>,
}

impl EndGate {
    /// Holds the response here until its gate opens.
    pub async fn wait(mut self) {
        self.held.send_modify(|held| *held += 1);
        // A closed sender leaves the stream held, as an engine stop expects.
        if self.open.wait_for(|is_open| *is_open).await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}
