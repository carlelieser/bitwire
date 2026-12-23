//! What the model knows: the list as the events tell it, each job off the
//! list and what Undo should hold of it, and each Undo a reply named.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use bw_app::Data;
use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord};
use bw_core::scheduler::holds_slot;

use super::calls::{Calls, Kind};

/// A job off the list.
#[derive(Clone, Debug)]
pub struct Gone {
    /// As the model last saw it on the list.
    pub record: JobRecord,
    /// When it left, on the engine's clock.
    pub at: Duration,
    /// Whether Undo can bring it back, when the model can tell.
    pub keeps: Option<bool>,
    pub undo: Option<RemovalId>,
}

#[derive(Clone, Debug)]
pub struct Undo {
    pub id: RemovalId,
    /// How many jobs it holds, when the model can tell.
    pub held: Option<usize>,
    /// When its window last started.
    pub started: Duration,
    /// Restores of it running that began alone while it was surely open.
    pub pinned: usize,
    /// Calls begun on it: restores, and removals that add to it.
    pub touched: usize,
    /// A restore emptied it.
    pub is_spent: bool,
}

#[derive(Default)]
pub struct Oracle {
    /// The list as `job.added`, `job.removed`, and `job.state` tell it.
    pub shadow: HashMap<JobId, State>,
    seen: usize,
    pub last_seen: HashMap<JobId, JobRecord>,
    pub gone: HashMap<JobId, Gone>,
    pub undos: Vec<Undo>,
    /// Jobs the person paused, until the person resumes them.
    pub paused: HashSet<JobId>,
    pub files_not_restored: HashSet<JobId>,
    pub window: Duration,
}

impl Oracle {
    pub fn new(listed: &[JobRecord], seen: usize, window: Duration) -> Self {
        Self {
            shadow: listed.iter().map(|job| (job.id, job.state)).collect(),
            seen,
            last_seen: listed.iter().map(|job| (job.id, job.clone())).collect(),
            window,
            ..Self::default()
        }
    }

    /// Replays the events since the last look; an event the shadow list
    /// cannot take is an I7 failure.
    pub fn replay(&mut self, events: &[DomainEvent], calls: &Calls, now: Duration) -> Result<(), String> {
        for event in &events[self.seen.min(events.len())..] {
            self.replay_one(event, calls, now)?;
        }
        self.seen = events.len();
        Ok(())
    }

    fn replay_one(&mut self, event: &DomainEvent, calls: &Calls, now: Duration) -> Result<(), String> {
        match event {
            DomainEvent::JobAdded { job, .. } => {
                let back = self.gone.remove(job).map(|gone| returning(gone.record.state));
                let before = self.shadow.insert(*job, back.unwrap_or(State::Queued));
                match before {
                    Some(state) => Err(format!("I7: {job} added while listed as {state:?}")),
                    None => Ok(()),
                }
            }
            DomainEvent::JobRemoved { job } => {
                let state = self
                    .shadow
                    .remove(job)
                    .ok_or(format!("I7: {job} removed while not listed"))?;
                let seen = self
                    .last_seen
                    .get(job)
                    .cloned()
                    .ok_or(format!("I7: {job} never seen"))?;
                let record = JobRecord { state, ..seen };
                let keeps = keeps(&record, &calls.removals_of(*job));
                let gone = Gone {
                    record,
                    at: now,
                    keeps,
                    undo: None,
                };
                self.gone.insert(*job, gone);
                Ok(())
            }
            DomainEvent::JobState {
                job,
                previous,
                current,
                ..
            } => self.changed(*job, (*previous, *current)),
            _ => Ok(()),
        }
    }

    fn changed(&mut self, job: JobId, (previous, current): (State, State)) -> Result<(), String> {
        let listed = self
            .shadow
            .get_mut(&job)
            .ok_or(format!("I7: {job} changed while not listed"))?;
        if *listed != previous {
            return Err(format!(
                "I7: {job} went {previous:?} -> {current:?}, but the events left it {listed:?}"
            ));
        }
        *listed = current;
        Ok(())
    }

    pub fn undo_mut(&mut self, id: RemovalId) -> Option<&mut Undo> {
        self.undos.iter_mut().find(|undo| undo.id == id)
    }

    /// Whether removal `undo` is surely still open at `now`.
    pub fn is_surely_open(&self, undo: &Undo, now: Duration) -> bool {
        !undo.is_spent && (undo.pinned > 0 || now < undo.started + self.window)
    }

    /// The jobs Undo must still hold at `now`: those it surely keeps, of a
    /// removal surely open, or removed so lately that its window cannot
    /// have closed.
    pub fn surely_held(&self, now: Duration) -> Vec<&Gone> {
        let is_held = |gone: &&Gone| {
            let undo = gone
                .undo
                .and_then(|id| self.undos.iter().find(|undo| undo.id == id));
            let is_open = match undo {
                Some(undo) => self.is_surely_open(undo, now),
                None => now < gone.at + self.window,
            };
            gone.keeps == Some(true) && is_open
        };
        self.gone.values().filter(is_held).collect()
    }
}

/// Whether Undo keeps `record` once removed, as every removal running
/// that names it would remove it; `None` when they differ, or the disk
/// decides.
fn keeps(record: &JobRecord, removals: &[&Kind]) -> Option<bool> {
    let verdicts: HashSet<Option<bool>> = removals
        .iter()
        .map(|kind| match kind {
            Kind::Remove { data, .. } => keeps_by(record, *data),
            _ => None,
        })
        .collect();
    match verdicts.len() {
        1 => verdicts.into_iter().next().flatten(),
        _ => None,
    }
}

/// Whether Undo keeps `record` removed as `data` says; `None` when that
/// depends on whether its part would go.
pub fn keeps_by(record: &JobRecord, data: Data) -> Option<bool> {
    let is_complete = record.state == State::Complete;
    match data {
        Data::Keep => Some(true),
        _ if is_complete => Some(true),
        _ => None,
    }
}

/// The state a job comes back in.
pub fn returning(state: State) -> State {
    if holds_slot(state) { State::Queued } else { state }
}
