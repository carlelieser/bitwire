//! A seeded model of one view (T1, ADR-0013): steps change the jobs or the
//! query, or read a window. After each, a client replica built only from
//! the emitted ops must show what the oracle shows.

use std::collections::{HashMap, HashSet};

use bw_app::views::{LiveBy, LiveSort, Reading, Seen, View, ViewQuery, ViewSort};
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
    pub replica: Vec<JobId>,
    pub version: u64,
    /// The window set on the view, as offset and count.
    pub window: (usize, usize),
    /// The jobs refreshed since the last change was taken.
    pub touched: HashSet<JobId>,
    /// Of those, the ones a refresh read as matching.
    pub matched: HashSet<JobId>,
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
            window: (0, 0),
            touched: HashSet::new(),
            matched: HashSet::new(),
            seen: HashMap::new(),
        };
        let count = model.rng.usize(1..=20);
        model.set_window(0, count);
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

    /// Moves the window: the change pending is told against the old one,
    /// and the reply's window, landed within the list (A-135), and the rows
    /// it brings in are those the replica shows.
    pub fn set_window(&mut self, offset: usize, count: usize) {
        let moved = self.view.set_window(offset, count);
        if moved.closed.is_some() {
            self.count("window with a change pending");
        }
        self.receive("window", moved.closed);
        let old = self.in_window(&self.replica);
        let landed = offset.min(self.replica.len().saturating_sub(count));
        self.window = (landed, count);
        let ids = self.in_window(&self.replica);
        let entered: Vec<JobId> = ids.iter().filter(|id| !old.contains(id)).copied().collect();
        if !entered.is_empty() {
            self.count("window brings rows in");
        }
        let reply = (moved.offset, moved.ids, moved.entered);
        assert_eq!(
            reply,
            (landed, ids, entered),
            "seed {}: the window reply",
            self.seed
        );
    }

    /// A new job, of a random name, state, size, place, and transfer.
    pub fn add(&mut self) -> JobId {
        let name = self.name();
        let mut record = job(self.next, &name);
        self.next += 1;
        record.state = state(self.rng.usize(..));
        record.total_bytes = self.rng.bool().then(|| self.size());
        record.position = self.rng.i64(0..20);
        let id = record.id;
        let reading = self.reading();
        self.jobs.put(record, reading);
        self.refresh(id);
        id
    }

    /// A size, 0 at times, which a live sort tells apart.
    pub fn size(&mut self) -> u64 {
        if self.rng.u8(..8) == 0 {
            0
        } else {
            self.rng.u64(1..50)
        }
    }

    /// A transfer as measured, idle at times, with values that often tie.
    pub fn reading(&mut self) -> Reading {
        Reading {
            bytes_per_second: self.rng.u64(0..8),
            connections: self.rng.u32(0..4),
        }
    }

    pub fn name(&mut self) -> String {
        let name = &self.names[self.rng.usize(..self.names.len())];
        format!("{}{name}", ["", "x "][self.rng.usize(..2)])
    }

    /// The view and the oracle both learn that job `id` changed; returns
    /// whether it arrived under a live sort.
    pub fn relay(&mut self, id: JobId) -> bool {
        let seen = self.jobs.seen(id, &self.view.query().filter);
        if matches!(seen, Seen::Matched(_)) {
            self.matched.insert(id);
        }
        self.view.refresh(seen);
        self.touched.insert(id);
        self.oracle.observe(id, &self.jobs)
    }

    /// As [`relay`](Self::relay), counting arrivals.
    pub fn refresh(&mut self, id: JobId) {
        if self.relay(id) {
            self.count("arrival");
            if let ViewSort::Live(LiveSort {
                direction: Direction::Descending,
                ..
            }) = self.view.query().sort
            {
                self.count("descending arrival");
            }
        }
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
}
