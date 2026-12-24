//! Each Undo as the spec says it lives (ARCHITECTURE §9.2): open while a
//! call uses it, then for the window after the last use ends; gone at
//! once when it holds nothing, and with its process.

use std::time::Duration;

use bw_core::ids::RemovalId;

/// How long a removal stays open once nothing uses it.
pub const WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Undo {
    pub id: RemovalId,
    /// Calls using it now.
    pub uses: usize,
    /// When its window closes, once nothing uses it.
    pub until: Option<Duration>,
    /// A call on it was dropped, and its batch may use it still, or a job
    /// it may hold is not known: the model cannot tell when it closes.
    pub is_uncertain: bool,
    /// Its process ended, or it emptied.
    pub is_gone: bool,
}

impl Undo {
    pub fn new(id: RemovalId) -> Self {
        Self {
            id,
            uses: 0,
            until: None,
            is_uncertain: false,
            is_gone: false,
        }
    }

    pub fn is_surely_open(&self, now: Duration) -> bool {
        let is_in_window = self.uses > 0 || self.until.is_some_and(|until| now < until);
        !self.is_gone && !self.is_uncertain && is_in_window
    }

    pub fn is_surely_closed(&self, now: Duration) -> bool {
        let is_past = self.uses == 0 && self.until.is_some_and(|until| now >= until);
        self.is_gone || (!self.is_uncertain && is_past)
    }

    /// A use ends at `now`; with `held` jobs left and none using it, its
    /// window starts, and without any it is gone.
    pub fn release(&mut self, now: Duration, held: usize) {
        self.uses = self.uses.saturating_sub(1);
        if self.uses > 0 {
            return;
        }
        self.until = Some(now + WINDOW);
        self.is_gone |= held == 0;
    }
}

#[derive(Default)]
pub struct Undos(pub Vec<Undo>);

impl Undos {
    pub fn get(&self, id: RemovalId) -> Option<&Undo> {
        self.0.iter().find(|undo| undo.id == id)
    }

    pub fn get_mut(&mut self, id: RemovalId) -> Option<&mut Undo> {
        self.0.iter_mut().find(|undo| undo.id == id)
    }

    pub fn is_surely_open(&self, id: RemovalId, now: Duration) -> bool {
        self.get(id).is_some_and(|undo| undo.is_surely_open(now))
    }

    /// Whether removal `id` surely is not open: never named, closed, or gone.
    pub fn is_surely_closed(&self, id: RemovalId, now: Duration) -> bool {
        self.get(id).is_none_or(|undo| undo.is_surely_closed(now))
    }

    /// Every Undo dies with its process.
    pub fn end_all(&mut self) {
        for undo in &mut self.0 {
            undo.is_gone = true;
        }
    }

    pub fn ids(&self) -> Vec<RemovalId> {
        self.0.iter().map(|undo| undo.id).collect()
    }
}
