use std::time::Duration;

use bw_core::ids::RemovalId;

pub const WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Undo {
    pub id: RemovalId,
    pub uses: usize,
    pub until: Option<Duration>,
    /// A call on it was dropped, and its batch may use it still, or a job
    /// it may hold is not known: the model cannot tell when it closes.
    pub is_uncertain: bool,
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

    pub fn is_surely_closed(&self, id: RemovalId, now: Duration) -> bool {
        self.get(id).is_none_or(|undo| undo.is_surely_closed(now))
    }

    pub fn end_all(&mut self) {
        for undo in &mut self.0 {
            undo.is_gone = true;
        }
    }

    pub fn ids(&self) -> Vec<RemovalId> {
        self.0.iter().map(|undo| undo.id).collect()
    }
}
