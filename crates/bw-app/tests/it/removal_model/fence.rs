//! Once a process ends, by a crash or after its stop returned, each call
//! it still makes to the store or the disk waits for good, as a dead
//! process's would.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::det::{HashSet, Signal};
use super::ledger::{Entry, Ledger};

pub struct Fence {
    is_ended: AtomicBool,
    is_stopped: AtomicBool,
    ledger: Arc<Ledger>,
}

impl Fence {
    pub fn new(ledger: Arc<Ledger>) -> Self {
        Self {
            is_ended: AtomicBool::new(false),
            is_stopped: AtomicBool::new(false),
            ledger,
        }
    }

    pub fn is_alive(&self) -> bool {
        !self.is_ended.load(Ordering::SeqCst)
    }

    /// A crash.
    pub fn end(&self) {
        self.is_ended.store(true, Ordering::SeqCst);
    }

    pub fn stop(&self) {
        self.is_stopped.store(true, Ordering::SeqCst);
        self.end();
    }

    /// Work a batch begins after its stop returned is noted: a stop must
    /// find each batch done or not begun.
    pub async fn alive(&self, what: &'static str) {
        if self.is_alive() {
            return;
        }
        self.after_stop(what);
        std::future::pending::<()>().await;
    }

    pub async fn still(&self) {
        if !self.is_alive() {
            std::future::pending::<()>().await;
        }
    }

    pub fn after_stop(&self, what: &'static str) {
        if self.is_stopped.load(Ordering::SeqCst) {
            self.ledger.note(Entry::AfterStop(what));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gate {
    ReadOf(bw_core::ids::JobId),
    Queues,
    AfterRemoval,
    Trash,
    Untrash,
    Discard,
    Hash,
    Finalize,
}

#[derive(Default)]
pub struct Gates {
    armed: Mutex<HashSet<Gate>>,
    held: Mutex<Vec<Gate>>,
    /// How many times the gates opened.
    is_open: Signal<u64>,
}

impl Gates {
    pub fn arm(&self, gate: Gate) {
        self.armed.lock().expect("gates").insert(gate);
    }

    pub fn held(&self) -> Vec<Gate> {
        self.held.lock().expect("gates").clone()
    }

    pub fn is_store_quiet(&self) -> bool {
        let armed = self
            .armed
            .lock()
            .expect("gates")
            .iter()
            .copied()
            .any(is_store_gate);
        !armed && !self.held().into_iter().any(is_store_gate)
    }

    pub fn open_all(&self) {
        self.armed.lock().expect("gates").clear();
        self.is_open.modify(|round| *round += 1);
    }

    pub async fn pass(&self, gate: Gate, on_hold: impl FnOnce()) {
        if self.is_armed(gate) {
            on_hold();
        }
        self.pass_any(&[gate]).await;
    }

    fn is_armed(&self, gate: Gate) -> bool {
        self.armed.lock().expect("gates").contains(&gate)
    }

    pub async fn pass_any(&self, gates: &[Gate]) {
        let found = {
            let mut armed = self.armed.lock().expect("gates");
            gates.iter().copied().find(|gate| armed.remove(gate))
        };
        let Some(gate) = found else {
            return;
        };
        let round = self.is_open.read(|round| *round);
        self.held.lock().expect("gates").push(gate);
        self.is_open.wait_for(|now| *now > round).await;
        let mut held = self.held.lock().expect("gates");
        if let Some(index) = held.iter().position(|one| *one == gate) {
            held.remove(index);
        }
    }
}

/// A store call may hold the jobs lock.
pub fn is_store_gate(gate: Gate) -> bool {
    matches!(gate, Gate::ReadOf(_) | Gate::Queues | Gate::AfterRemoval)
}
