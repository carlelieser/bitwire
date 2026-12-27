//! `watch`: a live, full-screen view of downloads. The state, the keys, and
//! the screen are pure — the terminal view and the `--json` stream that drive
//! them are separate — so each is tested on its own.

mod controls;
mod engine;
pub mod keys;
pub mod screen;
mod stream;
mod tui;

use std::cmp::Ordering;
use std::collections::HashMap;

use bw_core::api::job::JobView;

use crate::connect::Connect;
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;
use crate::state::StateName;

/// `watch` as the command runs it: `--json` streams, a terminal draws the
/// view, and anywhere else the command says so and points at `--json`.
pub async fn run(ctx: Ctx<'_, impl Connect>, console: &mut Console<'_>) -> Result<Printed, Failure> {
    if ctx.output.is_json {
        return stream::run(ctx, console).await;
    }
    if console.terminal().width.is_none() {
        return Err(Failure::new(exit::USAGE, "watch needs a terminal")
            .hint("use 'bitwire watch --json' to stream progress"));
    }
    tui::run(ctx, console).await
}

/// What the screen is doing, so a key means the right thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    /// Typing a filter; every printable key goes into the filter.
    Filtering,
    /// The help overlay is up; any key returns to [`Mode::Normal`].
    Help,
    /// A removal is awaiting its inline confirmation.
    Confirming,
}

/// The column `s` cycles through; [`Sort::Queue`] is the engine's own order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Queue,
    Name,
    Size,
    Progress,
    State,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Queue => Self::Name,
            Self::Name => Self::Size,
            Self::Size => Self::Progress,
            Self::Progress => Self::State,
            Self::State => Self::Queue,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::Name => "name",
            Self::Size => "size",
            Self::Progress => "progress",
            Self::State => "state",
        }
    }
}

/// What a key asks the engine to do to one job, once the screen is sure of
/// it. The id is the job's; the method is the engine call that carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    Pause(String),
    Resume(String),
    Retry(String),
    Remove(String),
}

impl Pending {
    pub fn method(&self) -> &'static str {
        match self {
            Self::Pause(_) => "job.pause",
            Self::Resume(_) => "job.resume",
            Self::Retry(_) => "job.retry",
            Self::Remove(_) => "job.remove",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Pause(id) | Self::Resume(id) | Self::Retry(id) | Self::Remove(id) => id,
        }
    }
}

/// True while a job is downloading now, as the header counts them.
pub fn is_active(job: &JobView) -> bool {
    StateName::of(job.state) == StateName::Downloading
}

/// Everything the screen draws from, gathered as the engine reports.
pub struct Watch {
    /// The jobs as the engine last listed them, in the engine's order.
    pub jobs: Vec<JobView>,
    /// The rate each job last reported, by id.
    pub rates: HashMap<String, u64>,
    /// The global download limit, for the header.
    pub limit: Option<u64>,
    /// The place in the displayed rows the selection rests on.
    pub selected: usize,
    pub filter: String,
    pub sort: Sort,
    pub mode: Mode,
    /// The job a removal is awaiting confirmation for.
    pub confirming: Option<String>,
    /// True while the engine is unreachable; the header says so.
    pub disconnected: bool,
}

impl Watch {
    #[must_use]
    pub fn new(jobs: Vec<JobView>, limit: Option<u64>) -> Self {
        Self {
            jobs,
            rates: HashMap::new(),
            limit,
            selected: 0,
            filter: String::new(),
            sort: Sort::default(),
            mode: Mode::Normal,
            confirming: None,
            disconnected: false,
        }
    }

    /// The list the engine just sent, replacing the old one. Rates of jobs it
    /// no longer holds are dropped, and the selection is kept in range.
    pub fn set_jobs(&mut self, jobs: Vec<JobView>) {
        self.jobs = jobs;
        self.rates
            .retain(|id, _| self.jobs.iter().any(|job| job.id == *id));
        let last = self.displayed().len().saturating_sub(1);
        self.selected = self.selected.min(last);
    }

    /// The jobs to show: those matching the filter, in the sort's order.
    pub fn displayed(&self) -> Vec<&JobView> {
        let mut shown: Vec<&JobView> = self
            .jobs
            .iter()
            .filter(|job| self.filter.is_empty() || has_word(&job.name, &self.filter))
            .collect();
        shown.sort_by(|a, b| self.compare(a, b));
        shown
    }

    /// The job the selection rests on, if the displayed list has one.
    #[must_use]
    pub fn selected_job(&self) -> Option<&JobView> {
        self.displayed().get(self.selected).copied()
    }

    /// The rate a job last reported, `0` when it has reported none.
    pub fn rate_of(&self, job: &JobView) -> u64 {
        self.rates.get(&job.id).copied().unwrap_or(0)
    }

    /// The combined rate of the jobs downloading now, for the header.
    pub fn total_rate(&self) -> u64 {
        self.jobs
            .iter()
            .filter(|job| is_active(job))
            .filter_map(|job| self.rates.get(&job.id))
            .sum()
    }

    /// How many jobs are downloading now, for the header.
    pub fn active_count(&self) -> usize {
        self.jobs.iter().filter(|job| is_active(job)).count()
    }

    fn compare(&self, a: &JobView, b: &JobView) -> Ordering {
        match self.sort {
            Sort::Queue => Ordering::Equal,
            Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            Sort::Size => a.total_bytes.unwrap_or(0).cmp(&b.total_bytes.unwrap_or(0)),
            Sort::Progress => share_of(a).cmp(&share_of(b)),
            Sort::State => a.state.rank().cmp(&b.state.rank()),
        }
    }
}

/// Whether `name` holds `filter`, ignoring case.
fn has_word(name: &str, filter: &str) -> bool {
    name.to_lowercase().contains(&filter.to_lowercase())
}

/// The share done as a whole percent, `0` when the size is unknown.
fn share_of(job: &JobView) -> u64 {
    match job.total_bytes {
        Some(0) | None => 0,
        Some(total) => {
            let done = u128::from(job.completed_bytes.min(total)) * 100 / u128::from(total);
            done as u64
        }
    }
}
