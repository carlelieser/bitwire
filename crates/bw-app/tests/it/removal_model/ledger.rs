//! Everything that happened, in one order: each transaction the store
//! took or refused, each operation the disk did, each event the engine
//! published, and when each call began and answered. The model checks the
//! engine against this record, never against what the engine says it did.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_core::ports::{DomainEvent, EventSink, StateWrite};
use bw_testkit::fakes::{ManualClock, StorageOp};

#[derive(Clone, Debug)]
pub enum Entry {
    /// A transaction the store took, or refused as a failing disk.
    Tx {
        writes: Vec<StateWrite>,
        is_refused: bool,
    },
    Op(StorageOp),
    /// A Trash move or a restore from the Trash, of the file it names, a
    /// part's deletion, a read of a part, a finalize, or the return of a
    /// removal's commit, that waits at a gate the model closed.
    Held(&'static str, Option<std::path::PathBuf>),
    Event(DomainEvent),
    /// Call `n` of the sequence began.
    Began(usize),
    /// Call `n` answered.
    Answered(usize),
    /// The engine's process ended, by a crash or once its stop returned.
    Ended,
    /// A process whose stop returned still called the store or the disk,
    /// or published.
    AfterStop(&'static str),
    /// A new engine started over the same store and disk.
    Started,
    /// The engine that started is up: its start returned.
    Up,
}

#[derive(Clone, Debug)]
pub struct Noted {
    /// On the engine's clock.
    pub at: Duration,
    pub entry: Entry,
}

pub struct Ledger {
    entries: Mutex<Vec<Noted>>,
    clock: Arc<ManualClock>,
}

impl Ledger {
    pub fn new(clock: Arc<ManualClock>) -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
            clock,
        }
    }

    pub fn note(&self, entry: Entry) {
        let at = self.clock.elapsed();
        self.entries.lock().expect("ledger").push(Noted { at, entry });
    }

    /// The entries from `from` on.
    pub fn since(&self, from: usize) -> Vec<Noted> {
        let entries = self.entries.lock().expect("ledger");
        entries[from.min(entries.len())..].to_vec()
    }
}

/// The events of one engine, noted until its process ends.
pub struct Sink {
    pub ledger: Arc<Ledger>,
    pub fence: Arc<super::fence::Fence>,
}

impl EventSink for Sink {
    fn publish(&self, event: DomainEvent) {
        if self.fence.is_alive() {
            self.ledger.note(Entry::Event(event));
        }
    }
}
