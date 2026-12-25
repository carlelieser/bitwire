//! What the model knows, learned only from the ledger: the store's
//! transactions, the disk's operations, the events, and when each call
//! began and answered. Nothing here is read from the engine's replies;
//! the replies are checked against it.

use super::det::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bw_core::ids::{JobId, RemovalId};
use bw_testkit::fakes::MemoryStorage;

use super::calls::Kind;
use super::coverage::Coverage;
use super::mirror::Mirror;
use super::on_pause::Pausing;
use super::taken::Taken;
use super::truth::Rows;
use super::undos::Undos;

/// Whether a removal surely is open, as a call on it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Surely,
    Not,
    Unknown,
}

pub use super::on_restored::Restoring;
pub use super::removing::Removing;

/// An add of a link as the model follows it.
#[derive(Clone, Debug)]
pub struct Adding {
    /// The name its link gives.
    pub wanted: PathBuf,
    pub began: Duration,
    /// Something happened to that name on disk while it ran.
    pub is_disturbed: bool,
}

pub struct Oracle {
    pub rows: Rows,
    pub taken: Vec<Taken>,
    pub undos: Undos,
    pub kinds: HashMap<usize, Kind>,
    pub removing: HashMap<usize, Removing>,
    pub restoring: HashMap<usize, Restoring>,
    pub adding: HashMap<usize, Adding>,
    /// Calls dropped, or ended with their process; they never answer.
    pub dropped: HashSet<usize>,
    pub mirror: Mirror,
    /// How far the ledger has been read.
    pub seen: usize,
    pub is_alive: bool,
    /// When the stop of the process running began.
    pub stop_began: Option<Duration>,
    /// Whether the user category the model adds is in effect; `None`
    /// while a change of it runs.
    pub has_clips: Option<bool>,
    pub coverage: Coverage,
    /// Jobs whose own write the store refused since this process began:
    /// their task ends with it, as on main, and nothing drives them till a
    /// restart.
    pub stranded: HashSet<JobId>,
    pub pausing: Pausing,
    /// Each file a listed job's finalize placed, by path.
    pub placed_by: HashMap<PathBuf, JobId>,
    /// Jobs whose finalize numbered their file away from its planned name.
    pub numbered: HashSet<JobId>,
    /// Parts a disk call holds at a gate, each with the call's operation.
    pub held_parts: Vec<(&'static str, PathBuf)>,
    /// Jobs paused as they verified, whose transfer may wait for another's
    /// placing, which no pause ends, as in main.
    pub verify_paused: HashSet<JobId>,
    pub is_case_insensitive: bool,
    /// The disk, as the storage fake has it.
    pub disk: Arc<MemoryStorage>,
    pub owed: super::owed::Owed,
}

impl Oracle {
    pub fn new(disk: Arc<MemoryStorage>, is_case_insensitive: bool) -> Self {
        Self {
            rows: Rows::default(),
            taken: Vec::new(),
            undos: Undos::default(),
            kinds: HashMap::default(),
            removing: HashMap::default(),
            restoring: HashMap::default(),
            adding: HashMap::default(),
            dropped: HashSet::default(),
            mirror: Mirror::default(),
            seen: 0,
            is_alive: false,
            stop_began: None,
            has_clips: Some(true),
            coverage: Coverage::default(),
            stranded: HashSet::default(),
            pausing: Pausing::default(),
            placed_by: HashMap::default(),
            numbered: HashSet::default(),
            held_parts: Vec::new(),
            verify_paused: HashSet::default(),
            is_case_insensitive,
            disk,
            owed: super::owed::Owed::default(),
        }
    }

    /// Notes what `step` is about to do that the ledger will not say.
    pub fn before(&mut self, world: &super::world::World, step: &super::steps::Step) {
        use super::steps::Step;
        let now = world.clock.elapsed();
        match step {
            Step::Clips(_) => self.has_clips = None,
            // Every call a gate holds goes on.
            Step::Release | Step::Restart => {
                self.held_parts.clear();
                self.verify_paused.clear();
            }
            Step::Crash if self.is_alive => self.coverage.count("crash"),
            Step::Refuse(super::store::Refusal::TransferOf(_)) => self.coverage.count("transfer refused"),
            Step::Remove { ids, .. } if ids.iter().collect::<HashSet<_>>().len() > super::world::BATCH => {
                self.coverage.count("batched");
            }
            Step::Restore { undo, .. }
                if self.undos.get(*undo).is_some_and(|undo| undo.until == Some(now)) =>
            {
                self.coverage.count("restore at the window's end");
            }
            Step::Advance(by) if self.is_past_stop_bound(world, now + *by) => {
                self.coverage.count("stop past its bound")
            }
            _ => {}
        }
    }

    pub fn fold(&self, path: &Path) -> String {
        super::spec::fold(path, self.is_case_insensitive)
    }

    /// Whether something may have the name `wanted`, besides job `except`:
    /// a job on the list, a job Undo may hold, or a file or part on disk.
    /// Jobs' names are compared ignoring case whatever the volume (A-59);
    /// files on disk as the volume compares them.
    pub fn is_name_maybe_taken(&self, wanted: &Path, except: Option<JobId>, now: Duration) -> bool {
        let claim_key = super::spec::fold(wanted, true);
        let is_key = |path: &Path| super::spec::fold(path, true) == claim_key;
        let key = self.fold(wanted);
        let is_file_key = |path: &Path| self.fold(path) == key;
        let listed = self.rows.jobs.values().filter(|job| Some(job.id) != except);
        let is_listed = listed.into_iter().any(|job| {
            let part = self.rows.part(job.id).map(|part| super::spec::path_in(job, part));
            is_key(&super::spec::path_in(job, &job.name)) || part.is_some_and(|part| is_key(&part))
        });
        // Undo holds every job a batch took until its file work is done,
        // which only the batch's reply tells.
        let is_maybe = |one: &&Taken| is_held(one) || (!one.is_reported && !one.is_ended && !one.is_back);
        let maybe_held = self.taken.iter().filter(is_maybe).filter(|one| {
            one.undo
                .is_none_or(|undo| !self.undos.is_surely_closed(undo, now))
        });
        let is_held_name = maybe_held
            .into_iter()
            .any(|one| is_key(&one.file()) || one.part_path().is_some_and(|part| is_key(&part)));
        let on_disk = self.disk.files().into_iter().chain(self.disk.parts());
        is_listed || is_held_name || on_disk.into_iter().any(|path| is_file_key(&path))
    }
    /// Jobs removal `undo` holds now, as far as the model knows: restorable,
    /// not back, and of the process running. A job a call adding to `undo`
    /// took is held from the take, before that call answers.
    pub fn held(&self, undo: RemovalId) -> usize {
        let into = |one: &Taken| {
            one.undo
                .or_else(|| one.call().and_then(|call| self.undo_of(call)))
        };
        let held = self.taken.iter().filter(|one| into(one) == Some(undo));
        held.filter(|one| is_held(one)).count()
    }

    /// Whether a stop runs, with only disk calls held, and `until` is past
    /// its bound, so the model sees whether it returned in time.
    fn is_past_stop_bound(&self, world: &super::world::World, until: Duration) -> bool {
        let is_stopping = self.kinds.values().any(|kind| matches!(kind, Kind::Stop));
        let began = self.stop_began.filter(|_| is_stopping && self.is_alive);
        let is_crossed = began.is_some_and(|began| until >= began + super::invariants::STOP_BOUND);
        is_crossed && world.gates.is_store_quiet() && !world.gates.held().is_empty()
    }

    /// Where in `taken` the jobs removal `undo` holds for sure are.
    pub fn owed(&self, undo: RemovalId) -> Vec<usize> {
        let held = self.taken.iter().enumerate();
        let held = held.filter(|(_, one)| one.undo == Some(undo) && is_held(one));
        held.map(|(index, _)| index).collect()
    }

    /// Whether every job removal `undo` may hold is known to the model.
    pub fn is_held_known(&self, undo: RemovalId) -> bool {
        let maybe = |one: &&Taken| one.undo.is_none() && one.options.len() > 1;
        let is_ambiguous = self.taken.iter().filter(maybe).any(|one| {
            let intos = one.options.iter().map(|(call, _)| self.undo_of(*call));
            intos.into_iter().any(|into| into.is_none_or(|into| into == undo))
        });
        // A restore running stores its jobs before it lets go of their
        // records, and a batch running lets go of a job whose part is gone
        // only as it ends, so a call can find such records still held.
        let is_restoring = self.restoring.values().any(|restoring| restoring.undo == undo);
        let is_settling = self.taken.iter().any(|one| {
            let is_running = one.call().is_some_and(|call| self.removing.contains_key(&call));
            one.undo == Some(undo) && one.outcome == super::taken::Outcome::Final && is_running
        });
        let undo = self.undos.get(undo);
        let is_uncertain = is_ambiguous || is_restoring || is_settling;
        !is_uncertain && undo.is_some_and(|undo| !undo.is_uncertain)
    }

    /// Whether job `id`, on the list, is placing its file at a gate.
    pub fn is_placing(&self, id: JobId) -> bool {
        let job = self.rows.get(id);
        let part = job.and_then(|job| self.rows.part(job.id).map(|part| spec_path(job, part)));
        part.is_some_and(|part| self.held_parts.contains(&("finalize", part)))
    }

    /// Counts a removal running that names a job placing its file.
    pub fn meet_placing(&mut self) {
        let mut named = self.removing.values().flat_map(|removing| removing.ids.iter());
        if named.any(|id| self.is_placing(*id)) {
            self.coverage.count("met a job placing");
        }
    }

    pub fn undo_of(&self, call: usize) -> Option<RemovalId> {
        self.removing.get(&call).and_then(|removing| removing.into)
    }

    /// Call `n` was dropped: its batch in hand runs on, using its removal
    /// for as long as the model cannot tell.
    pub fn drop_call(&mut self, n: usize) {
        self.dropped.insert(n);
        self.kinds.remove(&n);
        let removal = self.removing.get_mut(&n).map(|removing| {
            removing.is_dropped = true;
            removing.into
        });
        let restore = self.restoring.get_mut(&n).map(|restoring| {
            restoring.is_dropped = true;
            restoring.undo
        });
        let undo = removal
            .flatten()
            .or(restore)
            .and_then(|undo| self.undos.get_mut(undo));
        if let Some(undo) = undo {
            undo.is_uncertain = true;
        }
    }

    /// The jobs Undo surely holds now: of a removal surely open, or of a
    /// removal call still running.
    pub fn surely_held(&self, now: Duration) -> Vec<&Taken> {
        let is_sure = |one: &&Taken| match one.undo {
            Some(undo) => self.undos.is_surely_open(undo, now),
            // A removal no call has named yet holds its jobs a window at least.
            None if one.is_own_removal && now < one.at + super::undos::WINDOW => true,
            None => one.options.iter().all(|(call, _)| {
                self.removing
                    .get(call)
                    .is_some_and(|removing| !removing.is_dropped)
            }),
        };
        self.taken
            .iter()
            .filter(|one| is_held(one) && is_sure(one))
            .collect()
    }
}

/// Whether Undo holds `one`: its data stays or is in the Trash, a restore
/// has not brought it back, and its process runs.
pub fn is_held(one: &Taken) -> bool {
    let is_pending = one.outcome == super::taken::Outcome::Pending;
    (one.outcome.is_restorable() || is_pending) && !one.is_back && !one.is_ended
}

fn spec_path(job: &bw_core::ports::JobRecord, name: &str) -> PathBuf {
    super::spec::path_in(job, name)
}
