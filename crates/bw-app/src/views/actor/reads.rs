//! What the actor reads from the store: a query's members and the facts
//! of jobs coming into the selection, in rounds, taking in the events that
//! arrive between them; and each job touched as it is now.

use std::collections::{HashMap, HashSet};

use bw_core::ids::JobId;
use bw_core::ports::{JobMatch, JobOrder, JobQuery, JobRecord};
use tokio::sync::broadcast::error::TryRecvError;

use super::run::{Actor, touched_by};
use crate::AppError;
use crate::views::key::{Member, ViewQuery, ViewSort};
use crate::views::selection::Facts;
use crate::views::view::{Keys, Seen};

/// How many jobs one round reads.
const ROUND: usize = 4_000;

/// The most ids one read names: the store binds a variable to each (#471).
const IDS_MOST: usize = 500;

/// Past this many jobs touched during a select's reads, all their facts
/// are read again instead (A-121 Q3).
const DIRTY_MOST: usize = 10_000;

/// The jobs events touched while facts were being read.
#[derive(Default)]
struct Dirty {
    ids: HashSet<JobId>,
    is_over: bool,
}

impl Dirty {
    fn take(&mut self, job: Option<JobId>, is_lost: bool) {
        if is_lost {
            self.is_over = true;
        }
        let Some(job) = job.filter(|_| !self.is_over) else {
            return;
        };
        self.ids.insert(job);
        if self.ids.len() > DIRTY_MOST {
            self.is_over = true;
            self.ids = HashSet::new();
        }
    }
}

impl Actor {
    /// The keys of the jobs `query` matches, read in rounds on a turn of
    /// the views' reads in whole; each round's records go once it is read.
    /// None once the client closed the view.
    pub(super) async fn read_keys(&mut self, query: &ViewQuery) -> Result<Option<Keys>, AppError> {
        let Some(_turn) = self.take_turn().await else {
            return Ok(None);
        };
        let mut keys = Keys::new(query.sort);
        for filter in named_apart(&query.filter) {
            self.read_rounds(query.sort, filter, &mut keys).await?;
        }
        Ok(Some(keys))
    }

    /// Takes the keys of the jobs `filter` matches into `keys`, in rounds,
    /// taking in the events that come between them.
    async fn read_rounds(
        &mut self,
        sort: ViewSort,
        filter: JobMatch,
        keys: &mut Keys,
    ) -> Result<(), AppError> {
        let order = match sort {
            ViewSort::Stored(order) => order,
            ViewSort::Live(_) => JobOrder::default(),
        };
        let mut round = JobQuery {
            filter,
            order,
            after: None,
            limit: ROUND,
        };
        loop {
            let page = self.ports.state.list_jobs(&round).await?;
            for job in &page.items {
                let reading = self.ports.readings.reading(job.id);
                keys.take(Member { job, reading }, self.view.is_selected(job.id));
            }
            self.drain(None);
            match page.next {
                Some(next) => round.after = Some(next),
                None => return Ok(()),
            }
        }
    }

    /// Applies each of `ids` as it is now, [`IDS_MOST`] at a time.
    pub(super) async fn refresh(&mut self, ids: &[JobId]) -> Result<(), AppError> {
        for part in ids.chunks(IDS_MOST) {
            self.refresh_part(part).await?;
        }
        Ok(())
    }

    async fn refresh_part(&mut self, ids: &[JobId]) -> Result<(), AppError> {
        let matched = self.matched(ids).await?;
        let jobs = self.jobs(ids).await?;
        let found: HashMap<JobId, &JobRecord> = jobs.iter().map(|job| (job.id, job)).collect();
        for id in ids {
            let seen = match found.get(id) {
                None => Seen::Gone(*id),
                Some(job) if !matched.contains(id) => Seen::Unmatched(job),
                Some(job) if self.shown.get(id) == Some(*job) => Seen::Same(job),
                Some(job) => Seen::Matched(job),
            };
            self.view.refresh(seen);
        }
        Ok(())
    }

    /// Those of `ids` the view's query matches, by the store's own search
    /// on the jobs named.
    async fn matched(&mut self, ids: &[JobId]) -> Result<HashSet<JobId>, AppError> {
        let mut filter = self.view.query().filter.clone();
        let named: Vec<JobId> = match filter.ids.as_slice() {
            [] => ids.to_vec(),
            only => ids.iter().filter(|id| only.contains(id)).copied().collect(),
        };
        if named.is_empty() {
            return Ok(HashSet::new());
        }
        let query = JobQuery {
            limit: named.len(),
            filter: {
                filter.ids = named;
                filter
            },
            order: JobOrder::default(),
            after: None,
        };
        let page = self.ports.state.list_job_ids(&query).await?;
        Ok(page.items.into_iter().map(|cursor| cursor.id).collect())
    }

    /// The jobs of `ids` that exist, in that order.
    pub(super) async fn jobs(&mut self, ids: &[JobId]) -> Result<Vec<JobRecord>, AppError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.ports.state.jobs_by_ids(ids).await?)
    }

    /// The facts of the jobs of `wanted` that exist, exact as the reads
    /// end: the jobs an event touched during the rounds are read again in
    /// one batch, or, past [`DIRTY_MOST`] of them, every round once more.
    pub(super) async fn facts_of(&mut self, wanted: &[JobId]) -> Result<HashMap<JobId, Facts>, AppError> {
        let mut dirty = Dirty::default();
        let mut facts = self.read_facts(wanted, &mut dirty).await?;
        if dirty.is_over {
            dirty = Dirty::default();
            facts = self.read_facts(wanted, &mut dirty).await?;
        }
        let again: Vec<JobId> = wanted
            .iter()
            .filter(|id| dirty.ids.contains(id))
            .copied()
            .collect();
        let fresh: HashMap<JobId, Facts> = self.jobs(&again).await?.iter().map(fact).collect();
        for id in again {
            match fresh.get(&id) {
                Some(found) => facts.insert(id, *found),
                None => facts.remove(&id),
            };
        }
        Ok(facts)
    }

    async fn read_facts(
        &mut self,
        ids: &[JobId],
        dirty: &mut Dirty,
    ) -> Result<HashMap<JobId, Facts>, AppError> {
        let mut facts = HashMap::new();
        for round in ids.chunks(ROUND) {
            let jobs = self.jobs(round).await?;
            facts.extend(jobs.iter().map(fact));
            self.drain(Some(dirty));
        }
        Ok(facts)
    }

    /// Takes in the events waiting, noting the jobs they touch in `dirty`
    /// too; a loss of events makes every job dirty.
    fn drain(&mut self, mut dirty: Option<&mut Dirty>) {
        loop {
            let taken = self.events.try_recv();
            let is_lost = matches!(taken, Err(TryRecvError::Lagged(_)));
            let job = match taken {
                Ok(event) => touched_by(&event),
                Err(TryRecvError::Lagged(_)) => None,
                Err(TryRecvError::Empty | TryRecvError::Closed) => return,
            };
            if is_lost {
                self.lagged();
            }
            self.touch(job);
            if let Some(dirty) = dirty.as_deref_mut() {
                dirty.take(job, is_lost);
            }
        }
    }
}

fn fact(job: &JobRecord) -> (JobId, Facts) {
    (job.id, Facts::of(job))
}

/// `filter` with the ids it names [`IDS_MOST`] at a time; whole when it
/// names none.
fn named_apart(filter: &JobMatch) -> Vec<JobMatch> {
    if filter.ids.is_empty() {
        return vec![filter.clone()];
    }
    let part = |ids: &[JobId]| JobMatch {
        ids: ids.to_vec(),
        ..filter.clone()
    };
    filter.ids.chunks(IDS_MOST).map(part).collect()
}
