//! A seeded model of one view (T1, ADR-0013): steps change the jobs or the
//! query, or read a window. After each, a client replica built only from
//! the emitted ops must show what the oracle shows.

use std::collections::HashMap;

use bw_app::views::{Emitted, LiveBy, LiveSort, Op, View, ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::JobState;
use bw_core::ports::{Direction, JobMatch, JobOrder, SortBy};
use bw_core::search::SearchText;
use fastrand::Rng;

use super::view_jobs::{Jobs, job, names, state};
use super::view_oracle::Oracle;

const SORTS: [SortBy; 7] = [
    SortBy::Id,
    SortBy::Added,
    SortBy::Name,
    SortBy::Size,
    SortBy::State,
    SortBy::Checksum,
    SortBy::Position,
];
const LIVE: [LiveBy; 4] = [LiveBy::Progress, LiveBy::Speed, LiveBy::Eta, LiveBy::Connections];
const WORDS: [&str; 6] = ["alpha", "beta", "echelle", "ete", "gamma", "zeta"];

pub struct Model {
    seed: u64,
    pub rng: Rng,
    pub jobs: Jobs,
    pub view: View,
    pub oracle: Oracle,
    names: Vec<String>,
    next: u64,
    replica: Vec<JobId>,
    version: u64,
    /// How often each step kind and each event that matters happened.
    pub seen: HashMap<String, u64>,
}

impl Model {
    pub fn new(seed: u64) -> Self {
        let jobs = Jobs::default();
        let query = ViewQuery {
            filter: JobMatch::default(),
            sort: ViewSort::Stored(JobOrder::default()),
        };
        let mut model = Self {
            seed,
            rng: Rng::with_seed(seed),
            view: View::open(query.clone(), &[]),
            oracle: Oracle::open(query, &jobs),
            jobs,
            names: names(),
            next: 1,
            replica: Vec::new(),
            version: 1,
            seen: HashMap::new(),
        };
        for _ in 0..12 {
            model.add();
        }
        model.check("opening");
        model
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn count(&mut self, what: &str) {
        *self.seen.entry(what.to_owned()).or_default() += 1;
    }

    /// A new job, of a random name, state, size, and place.
    pub fn add(&mut self) -> JobId {
        let name = self.name();
        let mut record = job(self.next, &name);
        self.next += 1;
        record.state = state(self.rng.usize(..));
        record.total_bytes = self.rng.bool().then(|| self.rng.u64(0..50));
        record.position = self.rng.i64(0..20);
        let id = record.id;
        let live = self.rng.u64(0..8);
        self.jobs.put(record, live);
        self.refresh(id);
        id
    }

    pub fn name(&mut self) -> String {
        let name = &self.names[self.rng.usize(..self.names.len())];
        format!("{}{name}", ["", "x "][self.rng.usize(..2)])
    }

    /// The view and the oracle both learn that job `id` changed.
    pub fn refresh(&mut self, id: JobId) {
        let seen = self.jobs.seen(id, &self.view.query().filter);
        self.view.refresh(seen);
        self.oracle.observe(id, &self.jobs);
    }

    pub fn random_job(&mut self) -> Option<JobId> {
        let records = self.jobs.records();
        (!records.is_empty()).then(|| records[self.rng.usize(..records.len())].id)
    }

    pub fn shown(&self) -> Vec<JobId> {
        self.oracle.members(&self.jobs)
    }

    pub fn random_query(&mut self) -> ViewQuery {
        let mut filter = JobMatch::default();
        if self.rng.u8(..3) > 0 {
            let kinds = (0..5)
                .filter(|_| self.rng.bool())
                .map(|pick| JobState::from(state(pick)));
            filter.states = kinds.collect();
        }
        if self.rng.u8(..4) == 0 {
            let word = WORDS[self.rng.usize(..WORDS.len())];
            filter.text = Some(SearchText::parse(word).expect("a short query"));
        }
        let direction = [Direction::Ascending, Direction::Descending][self.rng.usize(..2)];
        let sort = if self.rng.u8(..3) == 0 {
            let by = LIVE[self.rng.usize(..LIVE.len())];
            ViewSort::Live(LiveSort { by, direction })
        } else {
            let by = SORTS[self.rng.usize(..SORTS.len())];
            ViewSort::Stored(JobOrder { by, direction })
        };
        ViewQuery { filter, sort }
    }

    /// Takes the view's change, applies it to the replica, and compares
    /// the replica with the oracle.
    pub fn check(&mut self, step: &str) {
        let step = &format!("seed {}, {step}", self.seed);
        match self.view.take() {
            None => {}
            Some(Emitted::Changed { base, version, ops }) => self.apply(step, (base, version), &ops),
            Some(Emitted::Reset { version }) => {
                assert_eq!(version, self.version + 1, "{step}: a reset's version");
                self.count("reset");
                self.version = version;
                self.replica = self.view.rows(0, usize::MAX);
            }
        }
        let shown = self.shown();
        assert_eq!(self.replica, shown, "{step}: the replica");
        assert_eq!(self.view.total(), shown.len(), "{step}: total");
        assert_eq!(self.view.version(), self.version, "{step}: version");
    }

    fn apply(&mut self, step: &str, (base, version): (u64, u64), ops: &[Op]) {
        assert_eq!(base, self.version, "{step}: a change's base");
        assert_eq!(version, base + 1, "{step}: a change's version");
        assert!(!ops.is_empty(), "{step}: a change without ops");
        self.version = version;
        for op in ops {
            self.apply_op(step, *op);
        }
    }

    fn apply_op(&mut self, step: &str, op: Op) {
        let len = self.replica.len();
        match op {
            Op::Insert { at, id } => {
                assert!(at <= len, "{step}: {op:?} past the end");
                self.replica.insert(at, id);
            }
            Op::Remove { at } => {
                assert!(at < len, "{step}: {op:?} past the end");
                self.replica.remove(at);
            }
            Op::Move { from, to } => {
                let is_inside = from < len && to < len;
                assert!(is_inside, "{step}: {op:?} past the end");
                let id = self.replica.remove(from);
                self.replica.insert(to, id);
            }
        }
    }
}
