//! What the held-host server knows: the requests it holds, how many are
//! open on each host, and every arrival.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bw_testkit::fakes::Changes;
use tokio::sync::oneshot;

/// One request the server holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: u64,
    pub url: String,
    pub is_probe: bool,
}

/// How the server answers a held request.
pub(super) enum Answer {
    Serve,
    Fail,
}

#[derive(Default)]
pub(super) struct Ledger {
    pub next_id: u64,
    pub held: Vec<(Held, oneshot::Sender<Answer>)>,
    pub open: HashMap<String, usize>,
    pub peak_per_host: usize,
    pub peak: usize,
    /// Every request in the order it arrived.
    pub arrived: Vec<Held>,
    pub changes: Changes,
}

impl Ledger {
    pub fn open_now(&self) -> usize {
        self.open.values().sum()
    }
}

/// Counts a request as open until it is dropped.
pub(super) struct Open {
    pub ledger: Arc<Mutex<Ledger>>,
    pub host: String,
}

impl Drop for Open {
    fn drop(&mut self) {
        let mut ledger = self.ledger.lock().expect("lock");
        let open = ledger.open.get_mut(&self.host).expect("counted on arrival");
        *open -= 1;
        ledger.held.retain(|(_, answer)| !answer.is_closed());
        ledger.changes.report();
    }
}
