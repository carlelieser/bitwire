//! Named view cases (A-1.1 T1-a to T1-c, M13) and its cost at scale,
//! counted in work, never timed.

use bw_app::views::{Emitted, LiveBy, LiveSort, Op, SelectOp, Target, View, ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::JobState;
use bw_core::ports::{Direction, JobMatch, JobOrder, SortBy};

use crate::support::view_jobs::{Jobs, job, state};

fn by_name() -> ViewQuery {
    let order = JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    };
    ViewQuery {
        filter: JobMatch::default(),
        sort: ViewSort::Stored(order),
    }
}

fn by_speed() -> ViewQuery {
    let live = LiveSort {
        by: LiveBy::Speed,
        direction: Direction::Descending,
    };
    ViewQuery {
        filter: JobMatch::default(),
        sort: ViewSort::Live(live),
    }
}

fn only_queued(mut query: ViewQuery) -> ViewQuery {
    query.filter.states = vec![JobState::Queued];
    query
}

/// Jobs `a`, `b`, `c`, … numbered from 1, queued, with speeds 1, 2, 3, ….
fn jobs(count: u64) -> Jobs {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        let name = char::from(b'a' + u8::try_from(number - 1).expect("few")).to_string();
        jobs.put(job(number, &name), number);
    }
    jobs
}

fn id(number: u64) -> JobId {
    JobId::from_parts(number, u128::from(number))
}

fn open(query: ViewQuery, jobs: &Jobs) -> View {
    View::open(query.clone(), &jobs.members(&query.filter))
}

fn ops(emitted: Option<Emitted>) -> Vec<Op> {
    match emitted {
        Some(Emitted::Changed { ops, .. }) => ops,
        other => panic!("not a change: {other:?}"),
    }
}

#[test]
fn marks_carry_to_a_new_list_and_rejoin_at_their_key() {
    let mut jobs = jobs(3);
    jobs.get_mut(id(2)).state = state(1);
    let mut view = open(by_name(), &jobs);
    view.select(SelectOp::Set, &Target::Ids(vec![id(2), id(3)])).expect("held jobs");
    let queued = only_queued(by_name());
    assert!(view.update(queued.clone(), &jobs.members(&queued.filter)));
    assert_eq!(view.rows(0, 9), [id(2), id(1), id(3)]);
    assert!(view.update(by_name(), &jobs.members(&JobMatch::default())));
    assert_eq!(view.rows(0, 9), [id(1), id(2), id(3)]);
    assert_eq!(view.outside_count(), 0);
    assert!(matches!(view.take(), Some(Emitted::Reset { version: 2, .. })));
}

#[test]
fn a_removed_outside_job_leaves_in_one_change_and_is_not_sent_again() {
    let mut jobs = jobs(3);
    let queued = only_queued(by_name());
    let mut view = open(queued.clone(), &jobs);
    view.select(SelectOp::Set, &Target::Ids(vec![id(2)])).expect("a held job");
    jobs.get_mut(id(2)).state = state(1);
    view.refresh(jobs.seen(id(2), &queued.filter));
    assert_eq!(ops(view.take()), [Op::Move { from: 1, to: 0 }]);
    jobs.remove(id(2));
    view.refresh(jobs.seen(id(2), &queued.filter));
    let Some(Emitted::Changed { ops, selection, .. }) = view.take() else {
        panic!("one change");
    };
    assert_eq!(ops, [Op::Remove { at: 0 }]);
    assert_eq!(selection.expect("the totals changed").count, 0);
    view.refresh(jobs.seen(id(2), &queued.filter));
    assert_eq!(view.take(), None);
}

#[test]
fn a_frozen_member_keeps_its_index_and_newcomers_go_first() {
    let mut jobs = jobs(4);
    let query = only_queued(by_speed());
    let mut view = open(query.clone(), &jobs);
    assert_eq!(view.rows(0, 9), [id(4), id(3), id(2), id(1)]);
    jobs.set_live(id(1), 99);
    jobs.get_mut(id(1)).completed_bytes = 5;
    view.refresh(jobs.seen(id(1), &query.filter));
    assert_eq!(view.take(), None);
    view.select(SelectOp::Set, &Target::Ids(vec![id(3)])).expect("a held job");
    for (number, state) in [(3, state(1)), (2, state(1))] {
        jobs.get_mut(id(number)).state = state;
        view.refresh(jobs.seen(id(number), &query.filter));
    }
    jobs.put(job(5, "e"), 0);
    view.refresh(jobs.seen(id(5), &query.filter));
    let ops = ops(view.take());
    assert_eq!(ops[..2], [Op::Move { from: 1, to: 0 }, Op::Remove { at: 2 }]);
    assert_eq!(view.rows(0, 9), [id(3), id(5), id(4), id(1)]);
}

#[test]
fn choosing_the_same_live_sort_orders_by_the_values_then() {
    let mut jobs = jobs(3);
    let mut view = open(by_speed(), &jobs);
    jobs.set_live(id(1), 10);
    assert!(view.update(by_speed(), &jobs.members(&JobMatch::default())));
    assert!(matches!(view.take(), Some(Emitted::Reset { version: 2, .. })));
    assert_eq!(view.rows(0, 9), [id(1), id(3), id(2)]);
}

#[test]
fn the_same_stored_query_changes_nothing() {
    let jobs = jobs(3);
    let mut view = open(by_name(), &jobs);
    assert!(!view.update(by_name(), &jobs.members(&JobMatch::default())));
    assert_eq!(view.take(), None);
    assert_eq!(view.version(), 1);
}

fn many(count: u64) -> (Jobs, View) {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        jobs.put(job(number, &format!("job {number:06}")), 0);
    }
    let view = open(by_name(), &jobs);
    (jobs, view)
}

#[test]
fn a_rename_among_100000_members_costs_a_root_of_their_count() {
    let (mut jobs, mut view) = many(100_000);
    let before = view.work();
    jobs.get_mut(id(10)).name = "job 090000a".to_owned();
    view.refresh(jobs.seen(id(10), &JobMatch::default()));
    let work = view.work() - before;
    assert!(work <= 4 * 317, "a rename took {work} steps");
    assert_eq!(ops(view.take()), [Op::Move { from: 9, to: 89_999 }]);
}

#[test]
fn ten_thousand_removals_in_one_batch_are_one_reset() {
    let (mut jobs, mut view) = many(20_000);
    for number in 1..=10_000 {
        jobs.remove(id(number));
        view.refresh(jobs.seen(id(number), &JobMatch::default()));
    }
    assert!(matches!(view.take(), Some(Emitted::Reset { version: 2, .. })));
    assert_eq!(view.total(), 10_000);
    assert_eq!(view.rows(0, 1), [id(10_001)]);
    assert_eq!(view.take(), None);
}
