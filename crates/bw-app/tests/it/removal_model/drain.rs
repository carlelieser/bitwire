use std::path::Path;

use super::det::HashSet;

use bw_core::ids::QueueId;
use bw_core::job::State;
use bw_core::ports::JobRecord;

use super::model::Model;
use super::oracle::Oracle;
use super::spec;
use super::steps::Step;
use super::taken::{Outcome, Taken};
use super::undos::WINDOW;
use super::world::{RETRY, World};

const ROUNDS: usize = 6;

impl Model {
    pub async fn drain(&mut self, world: &World) -> Result<(), String> {
        world.gates.open_all();
        self.oracle.held_parts.clear();
        *world.store.refusal.lock().expect("refusal") = None;
        for (_, link) in world.made() {
            world.protocol.finish(&link);
        }
        for _ in 0..ROUNDS {
            if world.engine().is_none() {
                self.take(world, &Step::Restart).await?;
            }
            self.take(world, &Step::Release).await?;
            self.take(world, &Step::Advance(RETRY + std::time::Duration::from_secs(1)))
                .await?;
        }
        if !self.calls.is_empty() {
            return Err("calls never answered with every gate open".to_owned());
        }
        stalled(&self.oracle)?;
        belongs(&self.oracle)?;
        if let Some(differs) = self.oracle.mirror.differs(&self.oracle.rows) {
            return Err(differs);
        }
        self.after_windows(world).await
    }

    async fn after_windows(&mut self, world: &World) -> Result<(), String> {
        self.take(world, &Step::Advance(WINDOW)).await?;
        for undo in self.oracle.undos.ids() {
            self.take(
                world,
                &Step::Restore {
                    undo,
                    hold: None,
                    is_untrash_refused: false,
                },
            )
            .await?;
        }
        let removed: Vec<_> = self
            .oracle
            .taken
            .iter()
            .filter(|one| !one.is_back)
            .map(|one| one.id())
            // The model knows links only by the jobs it made, not by those an
            // add of the same link made again.
            .filter(|id| world.link_of(*id).is_some())
            .collect();
        for id in removed.into_iter().take(4) {
            self.take(world, &Step::AddAgain(id)).await?;
        }
        match self.calls.is_empty() {
            true => Ok(()),
            false => Err("calls after the windows closed never answered".to_owned()),
        }
    }
}

/// A job whose own write the store refused stalls, and so does its queue.
fn stalled(oracle: &Oracle) -> Result<(), String> {
    let is_at_rest =
        |state: State| matches!(state, State::Complete | State::Failed(_) | State::Paused { .. });
    let jobs = oracle.rows.jobs.values();
    let is_in_line = |state: State| spec::holds_slot(state) || state == State::Queued;
    let stranded = jobs.filter(|job| oracle.stranded.contains(&job.id) && is_in_line(job.status.state));
    let blocked: HashSet<QueueId> = stranded.map(|job| job.queue).collect();
    let is_behind = |job: &JobRecord| job.status.state == State::Queued && blocked.contains(&job.queue);
    let is_stuck = |job: &&JobRecord| {
        let is_excused = oracle.stranded.contains(&job.id) || is_behind(job);
        !is_at_rest(job.status.state) && !is_excused
    };
    let stuck = oracle.rows.jobs.values().find(is_stuck);
    match stuck {
        Some(job) => Err(format!(
            "{} stalled in {:?}, with nothing to wait for",
            job.id, job.status.state
        )),
        None => Ok(()),
    }
}

/// Engine faults outside removals the model excuses: they leave a job
/// unfinished with its file in place.
fn is_placed_unfinished(oracle: &Oracle, one: &Taken) -> bool {
    one.record.status.state != State::Complete && oracle.placed_by.get(&one.file()) == Some(&one.id())
}

fn is_file_listed(oracle: &Oracle, file: &Path) -> bool {
    let is_named = oracle
        .rows
        .jobs
        .values()
        .any(|job| spec::path_in(job, &job.source.name) == file);
    is_named
        || oracle
            .placed_by
            .get(file)
            .is_some_and(|job| oracle.rows.has(*job))
}

fn is_file_left(oracle: &Oracle, file: &Path) -> bool {
    oracle.taken.iter().any(|one| {
        let is_left = matches!(
            one.outcome,
            Outcome::Restorable { is_trashed: false } | Outcome::Refused(_) | Outcome::Cut
        );
        let is_finished = one.record.status.state == State::Complete;
        let is_its = one.file() == file && (is_finished && is_left || is_placed_unfinished(oracle, one));
        is_its || is_placed_before(oracle, one, file)
    })
}

/// A transfer paused while placing its file numbers its next file around it.
fn is_placed_before(oracle: &Oracle, one: &Taken, file: &Path) -> bool {
    oracle.placed_by.get(file) == Some(&one.id()) && one.file() != file
}

fn belongs(oracle: &Oracle) -> Result<(), String> {
    let stray = oracle
        .disk
        .files()
        .into_iter()
        .find(|file| !is_file_listed(oracle, file) && !is_file_left(oracle, file));
    if let Some(file) = stray {
        return Err(format!(
            "{} is on disk, and no job's choice left it there",
            file.display()
        ));
    }
    for part in oracle.disk.parts() {
        let is_listed = oracle.rows.jobs.values().any(|job| {
            oracle
                .rows
                .part(job.id)
                .is_some_and(|name| spec::path_in(job, name) == part)
        });
        let is_left = oracle
            .taken
            .iter()
            .any(|one| one.outcome != Outcome::Final && one.part_path() == Some(part.clone()));
        if !is_listed && !is_left {
            return Err(format!(
                "the part of {} is on disk, and no job's choice left it",
                part.display()
            ));
        }
    }
    Ok(())
}
