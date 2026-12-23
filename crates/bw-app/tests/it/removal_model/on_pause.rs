//! `engine.pauseAll` beside removals: it skips a job a removal has marked,
//! says so in its count, and that job is paused as the removal lets it go
//! if it stays; any other skip is a job that left the running meanwhile.

use super::det::{HashMap, HashSet};

use bw_app::{AppError, Bulk, Skip, Skipped};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::JobRecord;

use super::calls::Kind;
use super::oracle::Oracle;

/// What the model knows of the `engine.pauseAll` calls running.
#[derive(Default)]
pub struct Pausing {
    /// By call, the jobs a removal running beside it names.
    pub marked: HashMap<usize, HashSet<JobId>>,
    /// Jobs a pauseAll passed over, still to be paused at their unmark.
    pub owed: HashSet<JobId>,
    /// By call, the jobs it may pass over that a removal took meanwhile.
    pub taken: HashMap<usize, HashSet<JobId>>,
}

impl Pausing {
    /// A removal took job `id`: no pause running owes it anything.
    pub fn took(&mut self, id: JobId) {
        self.owed.remove(&id);
        for (call, marked) in &self.marked {
            if marked.contains(&id) {
                self.taken.entry(*call).or_default().insert(id);
            }
        }
    }
}

impl Oracle {
    /// A call began: a pauseAll notes the jobs removals running name, a
    /// removal adds its own to each pauseAll running, and a resume lets
    /// go of the pauses owed.
    pub fn pause_began(&mut self, n: usize, kind: &Kind) {
        match kind {
            Kind::PauseAll => {
                let named = self
                    .removing
                    .values()
                    .flat_map(|removing| removing.ids.iter().copied());
                self.pausing.marked.insert(n, named.collect());
            }
            Kind::Remove { ids, .. } => {
                for marked in self.pausing.marked.values_mut() {
                    marked.extend(ids.iter().copied());
                }
            }
            Kind::Resume(id) => {
                self.pausing.owed.remove(id);
            }
            _ => {}
        }
    }

    /// A pauseAll answered: each job it skipped was marked by a removal
    /// beside it, or is no longer running.
    pub fn paused_all(&mut self, n: usize, reply: &Result<Bulk<JobRecord>, AppError>) -> Result<(), String> {
        let marked = self.pausing.marked.remove(&n).unwrap_or_default();
        let taken = self.pausing.taken.remove(&n).unwrap_or_default();
        let Ok(paused) = reply else {
            return Ok(());
        };
        for Skipped { job, reason } in &paused.skipped {
            if matches!(reason, Skip::Failed(_)) {
                continue;
            }
            if marked.contains(job) {
                if !taken.contains(job) {
                    self.pausing.owed.insert(*job);
                }
                self.coverage.count("pause all passed over");
                continue;
            }
            let state = self.rows.get(*job).map(|row| row.state);
            if state.is_some_and(is_running) {
                return Err(format!(
                    "pauseAll skipped {job}, running in {state:?}, with no removal beside it"
                ));
            }
        }
        Ok(())
    }

    /// A removal answered: each job it skipped that a pauseAll passed over
    /// is paused, or has left the running, unless a removal still marks it
    /// or the store refused the job's own writes, the pause's among them.
    pub fn paid(&mut self, skipped: &[Skipped]) -> Result<(), String> {
        for Skipped { job, .. } in skipped {
            // The removal still marking it owes the pause, as it lets go.
            if self.removing.values().any(|removing| removing.ids.contains(job)) {
                continue;
            }
            let is_owed = self.pausing.owed.remove(job) && !self.stranded.contains(job);
            if !is_owed {
                continue;
            }
            let state = self.rows.get(*job).map(|row| row.state);
            if state.is_some_and(is_running) {
                return Err(format!(
                    "pauseAll passed over {job}, its removal skipped it, and it runs on in {state:?}"
                ));
            }
            self.coverage.count("paused at its unmark");
        }
        Ok(())
    }
}

fn is_running(state: State) -> bool {
    !state.is_terminal() && !matches!(state, State::Paused { .. })
}
