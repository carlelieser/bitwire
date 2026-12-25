//! The model checks the engine against this record, never against what
//! the engine says it did.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_core::ports::{DomainEvent, EventSink, StateWrite};
use bw_testkit::fakes::{ManualClock, StorageOp};

#[derive(Clone, Debug)]
pub enum Entry {
    Tx {
        writes: Vec<StateWrite>,
        is_refused: bool,
    },
    Op(StorageOp),
    Held(&'static str, Option<std::path::PathBuf>),
    Event(DomainEvent),
    Began(usize),
    Answered(usize),
    Ended,
    AfterStop(&'static str),
    Started,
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

    pub fn since(&self, from: usize) -> Vec<Noted> {
        let entries = self.entries.lock().expect("ledger");
        entries[from.min(entries.len())..].to_vec()
    }
}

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
