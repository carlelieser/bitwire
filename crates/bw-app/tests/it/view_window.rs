//! The window moves and resets the view reports (A-86).

use std::ops::RangeInclusive;

use bw_app::views::{Emitted, Totals, TotalsNews};
use bw_core::ids::JobId;

use crate::support::view_jobs::{Jobs, at_speed, by_name, by_speed, id, job, lettered, open};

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

/// Jobs named `001` to `{count}`, which the view by name lists in order.
fn numbered(count: u64) -> Jobs {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        jobs.put(job(number, &format!("{number:03}")), Default::default());
    }
    jobs
}

fn span(numbers: RangeInclusive<u64>) -> Vec<JobId> {
    numbers.map(id).collect()
}

/// A-135 Q3: an offset past the end lands at `total - count`, and the
/// reply's offset says where.
#[test]
fn an_offset_past_the_end_lands_on_the_last_full_window() {
    let mut view = open(&by_name(), &numbered(120));
    let moved = view.set_window(1_000, 50);
    assert_eq!(moved.offset, 70);
    assert_eq!(moved.ids, span(71..=120));
    assert_eq!(moved.entered, span(71..=120));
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
