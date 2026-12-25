//! The window moves and resets the view reports (A-86, A-135), and
//! whether rows are pending.

use bw_app::views::{Emitted, MAX_OPS, SelectOp, Target, Totals, TotalsNews};
use bw_core::job::State;
use bw_core::ports::JobMatch;

use crate::support::view_jobs::{at_speed, by_name, by_speed, id, job, lettered, numbered, open, span};
use crate::support::view_selecting::{Pick, ids, queued_by_name, select, start};

/// A-86: a window moved by half its size has exactly the new half as
/// entered.
#[test]
fn a_window_moved_by_half_enters_the_new_half() {
    let jobs = lettered(6);
    let mut view = open(&by_name(), &jobs);
    view.set_window(0, 4);
    let moved = view.set_window(2, 4);
    assert_eq!(moved.offset, 2);
    assert_eq!(moved.ids, [id(3), id(4), id(5), id(6)]);
    assert_eq!(moved.entered, [id(5), id(6)]);
    assert_eq!(moved.closed, None);
}

/// A-86: after a reset the next change is told against the window the
/// reset took, so a row the reset brought in is not entered again.
#[test]
fn a_change_after_a_reset_is_told_against_the_reset_window() {
    let mut jobs = lettered(4);
    let query = by_speed();
    let mut view = open(&query, &jobs);
    view.set_window(0, 2);
    assert_eq!(view.rows(0, 2), [id(4), id(3)]);
    jobs.set_reading(id(1), at_speed(10));
    assert!(view.update(query.clone(), &jobs.members(&query.filter)));
    assert_eq!(
        view.take(),
        Some(Emitted::Reset {
            version: 2,
            selection: Totals::default(),
        })
    );
    assert_eq!(view.rows(0, 2), [id(1), id(4)]);
    jobs.get_mut(id(4)).completed_bytes = 3;
    view.refresh(jobs.seen(id(4), &query.filter));
    let expected = Emitted::Changed {
        base: 2,
        version: 3,
        ops: vec![],
        entered: vec![],
        changed: vec![id(4)],
        selection: Totals::default(),
        news: TotalsNews::None,
    };
    assert_eq!(view.take(), Some(expected));
}

/// A-135 Q3: an offset is clamped so the window ends at the last row, and
/// the reply's offset says where it landed.
#[test]
fn an_offset_past_the_last_row_is_clamped() {
    let mut view = open(&by_name(), &numbered(120));
    let moved = view.set_window(1_000, 50);
    assert_eq!(moved.offset, 70);
    assert_eq!(moved.ids, span(71..=120));
    assert_eq!(moved.entered, span(71..=120));
}

/// A-135 (#241 round 2) Q2(b): the clamp holds whenever the window would
/// run past the end, an offset within the list included.
#[test]
fn a_window_running_past_the_end_is_clamped() {
    let mut view = open(&by_name(), &numbered(120));
    let moved = view.set_window(100, 50);
    assert_eq!((moved.offset, moved.ids), (70, span(71..=120)));
}

/// A-135 Q3: a window of no rows is empty, wherever it is.
#[test]
fn a_window_of_no_rows_is_empty() {
    let mut view = open(&by_name(), &numbered(4));
    view.set_window(0, 2);
    let moved = view.set_window(1, 0);
    assert_eq!((moved.offset, moved.ids, moved.entered), (1, vec![], vec![]));
    let moved = view.set_window(9, 0);
    assert_eq!((moved.offset, moved.ids, moved.entered), (4, vec![], vec![]));
}

/// A window larger than the list, from as far out as an offset goes,
/// lands at the top and shows every row; one of two at the far end shows
/// the last two.
#[test]
fn a_window_from_the_far_end_lands_within_the_list() {
    let mut view = open(&by_name(), &numbered(4));
    let moved = view.set_window(usize::MAX, usize::MAX);
    assert_eq!((moved.offset, moved.ids), (0, span(1..=4)));
    let moved = view.set_window(usize::MAX, 2);
    assert_eq!((moved.offset, moved.ids, moved.entered), (2, span(3..=4), vec![]));
}

/// A-135 Q3: the clamp counts the outside rows with the members, so the
/// window still ends at the last row.
#[test]
fn the_clamp_counts_the_outside_rows() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[1])));
    start(&mut jobs, &mut view, 1);
    assert_eq!((view.outside_count(), view.total()), (1, 3));
    let moved = view.set_window(9, 2);
    assert_eq!((moved.offset, moved.ids), (2, vec![id(3), id(4)]));
}

/// A-135 (#241 round 2) Q1: a change to the rows is pending until taken.
#[test]
fn rows_are_pending_after_a_row_change_until_taken() {
    let mut jobs = lettered(3);
    let mut view = open(&by_name(), &jobs);
    assert!(!view.has_rows_pending());
    jobs.put(job(4, "aa"), Default::default());
    view.refresh(jobs.seen(id(4), &JobMatch::default()));
    assert!(view.has_rows_pending());
    assert!(view.take().is_some());
    assert!(!view.has_rows_pending());
}

/// A-135 (#241 round 2) Q1: a selected job's bytes, off the window, change
/// the totals alone, so no rows are pending.
#[test]
fn a_bytes_only_change_leaves_no_rows_pending() {
    let mut jobs = lettered(3);
    let mut view = open(&by_name(), &jobs);
    view.set_window(0, 1);
    select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    let third = jobs.get_mut(id(3));
    third.total_bytes = Some(10);
    third.completed_bytes = 4;
    view.refresh(jobs.seen(id(3), &JobMatch::default()));
    assert_eq!(view.totals_news(), TotalsNews::BytesOnly);
    assert!(!view.has_rows_pending());
    jobs.get_mut(id(1)).state = State::Active;
    view.refresh(jobs.seen(id(1), &JobMatch::default()));
    assert!(view.has_rows_pending());
}

/// A-135 (#241 round 2): a reset pending, from a new query or from more
/// ops than one change holds, is rows pending until it is taken.
#[test]
fn a_pending_reset_is_rows_pending_until_taken() {
    let jobs = lettered(3);
    let mut view = open(&by_name(), &jobs);
    let query = queued_by_name();
    assert!(view.update(query.clone(), &jobs.members(&query.filter)));
    assert!(view.has_rows_pending());
    assert!(matches!(view.take(), Some(Emitted::Reset { .. })));
    assert!(!view.has_rows_pending());
    let mut jobs = numbered(0);
    let mut view = open(&by_name(), &jobs);
    for number in 1..=u64::try_from(MAX_OPS).expect("small") + 1 {
        jobs.put(job(number, &format!("{number:06}")), Default::default());
        view.refresh(jobs.seen(id(number), &JobMatch::default()));
    }
    assert!(view.has_rows_pending());
    assert!(matches!(view.take(), Some(Emitted::Reset { .. })));
    assert!(!view.has_rows_pending());
}
