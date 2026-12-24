//! What the selection cases share: queued jobs by name, and selecting
//! with the facts a store would give.

use bw_app::views::{
    Emitted, Facts, Op, PageLimit, SelectIds, SelectOp, Target, Totals, TotalsNews, View, ViewQuery, ViewSort,
};
use bw_core::ids::JobId;
use bw_core::job::{JobState, State};
use bw_core::ports::{Direction, JobMatch, JobOrder, SortBy};

use super::view_jobs::{Jobs, id};

/// A select: its op and its target.
pub struct Pick(pub SelectOp, pub Target);

/// The queued jobs, by name.
pub fn queued_by_name() -> ViewQuery {
    in_states(vec![JobState::Queued], name_order())
}

pub fn name_order() -> JobOrder {
    JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    }
}

pub fn in_states(states: Vec<JobState>, order: JobOrder) -> ViewQuery {
    let filter = JobMatch {
        states,
        ..JobMatch::default()
    };
    ViewQuery {
        filter,
        sort: ViewSort::Stored(order),
    }
}

pub fn ids_of(numbers: &[u64]) -> Vec<JobId> {
    numbers.iter().map(|number| id(*number)).collect()
}

pub fn ids(numbers: &[u64]) -> Target {
    Target::Ids(SelectIds::new(ids_of(numbers)).expect("1 to 1,000 ids"))
}

pub fn range(from: u64, to: u64) -> Target {
    Target::Range {
        from: id(from),
        to: id(to),
    }
}

pub fn limit(count: usize) -> PageLimit {
    PageLimit::new(count).expect("1 to 1,000")
}

/// Selects with the facts of the store's jobs.
pub fn select(view: &mut View, jobs: &Jobs, Pick(op, target): Pick) -> Totals {
    view.select(op, &target, |id| jobs.get(id).map(Facts::of))
}

/// Job `number` starts, so a query of queued jobs no longer matches it.
pub fn start(jobs: &mut Jobs, view: &mut View, number: u64) {
    jobs.get_mut(id(number)).state = State::Active;
    let filter = view.query().filter.clone();
    view.refresh(jobs.seen(id(number), &filter));
}

/// The ops of a change, and its totals when they are news.
pub fn change(emitted: Option<Emitted>) -> (Vec<Op>, Option<Totals>) {
    match emitted {
        Some(Emitted::Changed {
            ops, selection, news, ..
        }) => (ops, (news != TotalsNews::None).then_some(selection)),
        other => panic!("not a change: {other:?}"),
    }
}

/// How many are selected, how many of them match, and how many do not.
pub fn counts(totals: &Totals) -> (u64, u64, u64) {
    (totals.count, totals.match_count, totals.outside_count)
}
