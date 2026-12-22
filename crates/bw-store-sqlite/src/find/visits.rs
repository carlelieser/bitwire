//! How many jobs the statements of a page visit: while a count runs on
//! this thread, every read's conditions start with `bw_visit()`, which
//! counts each job it is called for.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
}

/// `clauses`, with `bw_visit()` before them while this thread counts, so
/// every job a statement reads calls it.
pub fn counted(mut clauses: Vec<&str>) -> Vec<&str> {
    if COUNTING.with(Cell::get) {
        clauses.insert(0, "bw_visit()");
    }
    clauses
}

/// A count of the jobs visited on one connection, from its start until it
/// is dropped.
pub struct Visits(Arc<AtomicUsize>);

impl Visits {
    pub fn start(connection: &Connection) -> Self {
        let visits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&visits);
        connection
            .create_scalar_function("bw_visit", 0, FunctionFlags::SQLITE_UTF8, move |_| {
                counter.fetch_add(1, Ordering::Relaxed);
                Ok(1)
            })
            .expect("register");
        COUNTING.with(|counting| counting.set(true));
        Self(visits)
    }

    pub fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for Visits {
    fn drop(&mut self) {
        COUNTING.with(|counting| counting.set(false));
    }
}
