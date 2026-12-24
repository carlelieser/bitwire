//! An engine's process, and the gates the model closes. Once a process
//! ends, by a crash or after its stop returned, nothing it still runs
//! reaches the store or the disk: each call waits for good, as a dead
//! process's would. A gate holds the next call of its kind until the model
//! opens every gate.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::det::{HashSet, Signal};
use super::ledger::{Entry, Ledger};

pub struct Fence {
    is_ended: AtomicBool,
    /// It ended as its stop returned, so nothing of it may still run.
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

    /// A crash: what still runs stops where it is.
    pub fn end(&self) {
        self.is_ended.store(true, Ordering::SeqCst);
    }

    /// The process exits once its stop returned.
    pub fn stop(&self) {
        self.is_stopped.store(true, Ordering::SeqCst);
        self.end();
    }

    /// Returns while the process lives; never once it has ended. A batch's
    /// work begun after its stop returned is noted: a stop finds each batch
    /// done or not begun.
    pub async fn alive(&self, what: &'static str) {
        if self.is_alive() {
            return;
        }
        self.after_stop(what);
        std::future::pending::<()>().await;
    }

    /// Returns while the process lives, for a call that reached the store
    /// or the disk before it ended; never once it has.
    pub async fn still(&self) {
        if !self.is_alive() {
            std::future::pending::<()>().await;
        }
    }

    /// Notes `what` when the process's stop returned.
    pub fn after_stop(&self, what: &'static str) {
        if self.is_stopped.load(Ordering::SeqCst) {
            self.ledger.note(Entry::AfterStop(what));
        }
    }
}

/// What a gate holds next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gate {
    /// A read of this job's record, or of jobs that include it, once read.
    ReadOf(bw_core::ids::JobId),
    /// A read of the queues, once read.
    Queues,
    /// The return of a transaction that took a job off the list.
    AfterRemoval,
    Trash,
    Untrash,
    Discard,
    /// A read of a part, as a verify hashes it.
    Hash,
    Finalize,
}

#[derive(Default)]
pub struct Gates {
    armed: Mutex<HashSet<Gate>>,
    /// Calls held now, by gate.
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

    /// Whether no call to the store waits at a gate, and no gate is armed
    /// to hold one.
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

    /// Lets every held call go on, and disarms every gate.
    pub fn open_all(&self) {
        self.armed.lock().expect("gates").clear();
        self.is_open.modify(|round| *round += 1);
    }

    /// Holds the caller when `gate` is armed, until the next opening, and
    /// calls `on_hold` first when it does.
    pub async fn pass(&self, gate: Gate, on_hold: impl FnOnce()) {
        if self.is_armed(gate) {
            on_hold();
        }
        self.pass_any(&[gate]).await;
    }

    fn is_armed(&self, gate: Gate) -> bool {
        self.armed.lock().expect("gates").contains(&gate)
    }

    /// Holds the caller when one of `gates` is armed, until the next opening.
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

/// Whether `gate` holds a call to the store, which may hold the jobs lock.
pub fn is_store_gate(gate: Gate) -> bool {
    matches!(gate, Gate::ReadOf(_) | Gate::Queues | Gate::AfterRemoval)
}
