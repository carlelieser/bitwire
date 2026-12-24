//! The window moves and resets the view reports (A-86).

use bw_app::views::{Emitted, Totals, TotalsNews};

use crate::support::view_jobs::{at_speed, id, lettered, open};
use crate::view_cases::{by_name, by_speed};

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
