//! Named view cases (frozen live keys, T1-c, M13) and its cost at scale,
//! counted in work, never timed.

use bw_app::views::{Emitted, LiveBy, LiveSort, MAX_OPS, Op, Reading, Totals, View, ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::JobState;
use bw_core::ports::{Direction, JobMatch, JobOrder, SortBy};

use crate::support::view_jobs::{Jobs, at_speed, job, state};

pub(crate) fn by_name() -> ViewQuery {
    let order = JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    };
    ViewQuery {
        filter: JobMatch::default(),
        sort: ViewSort::Stored(order),
    }
}

pub(crate) fn by_speed() -> ViewQuery {
    let live = LiveSort {
        by: LiveBy::Speed,
        direction: Direction::Descending,
    };
    let filter = JobMatch {
        states: vec![JobState::Queued],
        ..JobMatch::default()
    };
    ViewQuery {
        filter,
        sort: ViewSort::Live(live),
    }
}

/// Jobs `a`, `b`, `c`, … numbered from 1, queued, with speeds 1, 2, 3, ….
pub(crate) fn jobs(count: u64) -> Jobs {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        let name = char::from(b'a' + u8::try_from(number - 1).expect("few")).to_string();
        jobs.put(job(number, &name), at_speed(number));
    }
    jobs
}

pub(crate) fn id(number: u64) -> JobId {
    JobId::from_parts(number, u128::from(number))
}

pub(crate) fn open(query: &ViewQuery, jobs: &Jobs) -> View {
    View::open(query.clone(), &jobs.members(&query.filter))
}

fn ops(emitted: Option<Emitted>) -> Vec<Op> {
    match emitted {
        Some(Emitted::Changed { ops, .. }) => ops,
        other => panic!("not a change: {other:?}"),
    }
}

#[test]
fn a_frozen_member_keeps_its_index_and_newcomers_go_first() {
    let mut jobs = jobs(4);
    let query = by_speed();
    let mut view = open(&query, &jobs);
    assert_eq!(view.rows(0, 9), [id(4), id(3), id(2), id(1)]);
    jobs.set_reading(id(1), at_speed(99));
    jobs.get_mut(id(1)).completed_bytes = 5;
    view.refresh(jobs.seen(id(1), &query.filter));
    assert_eq!(view.take(), None);
    jobs.get_mut(id(3)).state = state(1);
    view.refresh(jobs.seen(id(3), &query.filter));
    for number in [5, 6] {
        jobs.put(job(number, "late"), Reading::default());
        view.refresh(jobs.seen(id(number), &query.filter));
    }
    let expected = [
        Op::Remove { at: 1 },
        Op::Insert { at: 0, id: id(5) },
        Op::Insert { at: 0, id: id(6) },
    ];
    assert_eq!(ops(view.take()), expected);
    assert_eq!(view.rows(0, 9), [id(6), id(5), id(4), id(2), id(1)]);
}

/// T1-c (A-1.1), without the selection: under a frozen live sort a member
/// that changes and still matches keeps its index and is told as changed
/// in the window; one that stops matching is removed, and the row below
/// shifts in.
#[test]
fn a_changed_member_keeps_its_index_under_a_frozen_sort() {
    let mut jobs = jobs(4);
    let query = by_speed();
    let mut view = open(&query, &jobs);
    assert_eq!(view.set_window(0, 2).closed, None);
    for (number, speed) in [(3, 99), (1, 50)] {
        jobs.set_reading(id(number), at_speed(speed));
        jobs.get_mut(id(number)).completed_bytes = 7;
        view.refresh(jobs.seen(id(number), &query.filter));
    }
    jobs.get_mut(id(4)).state = state(1);
    view.refresh(jobs.seen(id(4), &query.filter));
    let expected = Emitted::Changed {
        base: 1,
        version: 2,
        ops: vec![Op::Remove { at: 0 }],
        entered: vec![id(2)],
        changed: vec![id(3)],
        selection: None,
    };
    assert_eq!(view.take(), Some(expected));
    assert_eq!(view.rows(0, 9), [id(3), id(2), id(1)]);
}

#[test]
fn choosing_the_same_live_sort_orders_by_the_values_then() {
    let mut jobs = jobs(3);
    let query = by_speed();
    let mut view = open(&query, &jobs);
    jobs.set_reading(id(1), at_speed(10));
    assert!(view.update(query.clone(), &jobs.members(&query.filter)));
    assert_eq!(
        view.take(),
        Some(Emitted::Reset {
            version: 2,
            selection: Totals::default(),
        })
    );
    assert_eq!(view.rows(0, 9), [id(1), id(3), id(2)]);
}

#[test]
fn the_same_stored_query_changes_nothing() {
    let jobs = jobs(3);
    let mut view = open(&by_name(), &jobs);
    assert!(!view.update(by_name(), &jobs.members(&JobMatch::default())));
    assert_eq!(view.take(), None);
    assert_eq!(view.version(), 1);
}

#[test]
fn a_batch_of_more_than_max_ops_is_one_reset() {
    let mut jobs = jobs(0);
    let mut view = open(&by_name(), &jobs);
    for number in 1..=u64::try_from(MAX_OPS).expect("small") {
        jobs.put(job(number, "same"), Reading::default());
        view.refresh(jobs.seen(id(number), &JobMatch::default()));
    }
    assert_eq!(ops(view.take()).len(), MAX_OPS);
    jobs.remove(id(1));
    view.refresh(jobs.seen(id(1), &JobMatch::default()));
    jobs.put(job(1, "same"), Reading::default());
    for _ in 0..MAX_OPS {
        view.refresh(jobs.seen(id(1), &JobMatch::default()));
    }
    assert_eq!(
        ops(view.take()),
        [Op::Remove { at: 0 }, Op::Insert { at: 0, id: id(1) }]
    );
    for _ in 0..MAX_OPS / 2 {
        jobs.remove(id(1));
        view.refresh(jobs.seen(id(1), &JobMatch::default()));
        jobs.put(job(1, "same"), Reading::default());
        view.refresh(jobs.seen(id(1), &JobMatch::default()));
    }
    jobs.remove(id(1));
    view.refresh(jobs.seen(id(1), &JobMatch::default()));
    assert_eq!(
        view.take(),
        Some(Emitted::Reset {
            version: 4,
            selection: Totals::default(),
        })
    );
}

/// A-62: a row that moves within the window is changed, once however
/// often it is read; a newcomer is entered, and only entered.
#[test]
fn a_rename_within_the_window_is_changed_and_a_newcomer_entered() {
    let mut jobs = jobs(4);
    let mut view = open(&by_name(), &jobs);
    assert_eq!(view.set_window(0, 3).closed, None);
    rename(&mut jobs, &mut view, "bb", 1);
    jobs.put(job(5, "ab"), Reading::default());
    view.refresh(jobs.seen(id(5), &JobMatch::default()));
    let expected = Emitted::Changed {
        base: 1,
        version: 2,
        ops: vec![Op::Move { from: 0, to: 1 }, Op::Insert { at: 0, id: id(5) }],
        entered: vec![id(5)],
        changed: vec![id(1)],
        selection: None,
    };
    assert_eq!(view.take(), Some(expected));
    rename(&mut jobs, &mut view, "aa", 2);
    let expected = Emitted::Changed {
        base: 2,
        version: 3,
        ops: vec![Op::Move { from: 2, to: 0 }],
        entered: vec![],
        changed: vec![id(1)],
        selection: None,
    };
    assert_eq!(view.take(), Some(expected));
    assert_eq!(view.rows(0, 3), [id(1), id(5), id(2)]);
}

/// Job 1 takes `name` and is read `times` times.
fn rename(jobs: &mut Jobs, view: &mut View, name: &str, times: usize) {
    jobs.get_mut(id(1)).name = name.to_owned();
    for _ in 0..times {
        view.refresh(jobs.seen(id(1), &JobMatch::default()));
    }
}

/// A-62: moving the window first sends the change made in the old one;
/// a row the move brings in is in no `entered`, and the next change is
/// told against the new window.
#[test]
fn moving_the_window_sends_the_pending_change_against_the_old_one() {
    let mut jobs = jobs(5);
    let mut view = open(&by_name(), &jobs);
    assert_eq!(view.set_window(0, 2).closed, None);
    jobs.get_mut(id(2)).name = "z".to_owned();
    view.refresh(jobs.seen(id(2), &JobMatch::default()));
    let old = view.rows(0, 2);
    let expected = Emitted::Changed {
        base: 1,
        version: 2,
        ops: vec![Op::Move { from: 1, to: 4 }],
        entered: vec![id(3)],
        changed: vec![],
        selection: None,
    };
    assert_eq!(view.set_window(1, 2).closed, Some(expected));
    let ids = view.rows(1, 2);
    let brought: Vec<_> = ids.iter().filter(|id| !old.contains(id)).copied().collect();
    assert_eq!((ids, brought), (vec![id(3), id(4)], vec![id(4)]));
    assert_eq!(view.take(), None);
    jobs.get_mut(id(4)).completed_bytes = 1;
    view.refresh(jobs.seen(id(4), &JobMatch::default()));
    let in_place = Emitted::Changed {
        base: 2,
        version: 3,
        ops: vec![],
        entered: vec![],
        changed: vec![id(4)],
        selection: None,
    };
    assert_eq!(view.take(), Some(in_place));
}

fn many(count: u64) -> (Jobs, View) {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        jobs.put(job(number, &format!("job {number:06}")), Reading::default());
    }
    let view = open(&by_name(), &jobs);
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
    assert_eq!(
        view.take(),
        Some(Emitted::Reset {
            version: 2,
            selection: Totals::default(),
        })
    );
    assert_eq!(view.total(), 10_000);
    assert_eq!(view.rows(0, 1), [id(10_001)]);
    assert_eq!(view.take(), None);
}
