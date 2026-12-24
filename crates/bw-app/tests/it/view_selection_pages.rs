//! The selection read a page at a time (A-108 A1, A-118 Q4), and the
//! outside rows under a frozen live sort (T1-c, A-1.1).

use bw_app::views::{MAX_PAGE, Op, PageLimit, SelectOp, SelectedPage, StaleCursor, Target};
use bw_core::ids::JobId;

use crate::support::view_jobs::{Jobs, at_speed, id, job, lettered, open};
use crate::support::view_selecting::{Pick, change, ids, ids_of, limit, queued_by_name, select, start};
use crate::view_cases::by_speed;

fn page(numbers: &[u64], next: Option<u64>) -> SelectedPage {
    SelectedPage {
        ids: ids_of(numbers),
        next: next.map(id),
    }
}

fn span(numbers: std::ops::RangeInclusive<u64>) -> Vec<JobId> {
    numbers.map(id).collect()
}

/// A-108 A1: the selected ids in the view's order, outside rows first,
/// a page at a time from the last id given.
#[test]
fn the_selection_pages_in_the_views_order() {
    let mut jobs = lettered(6);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2, 4, 5, 6])));
    start(&mut jobs, &mut view, 5);
    assert_eq!(view.selected_page(None, limit(2)), Ok(page(&[5, 2], Some(2))));
    assert_eq!(view.selected_page(Some(id(2)), limit(2)), Ok(page(&[4, 6], None)));
    assert_eq!(view.selected_page(Some(id(6)), limit(2)), Ok(page(&[], None)));
}

/// A-118 Q4: a page after a job no longer selected is refused, so the
/// reader starts again rather than take an empty page for the end.
#[test]
fn a_page_after_a_job_no_longer_selected_is_refused() {
    let jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[1, 2, 3])));
    let first = view.selected_page(None, limit(1)).expect("a page");
    assert_eq!(first, page(&[1], Some(1)));
    select(&mut view, &jobs, Pick(SelectOp::Remove, ids(&[1])));
    assert_eq!(
        view.selected_page(Some(id(1)), limit(1)),
        Err(StaleCursor { after: id(1) })
    );
    let gone = id(99);
    assert_eq!(
        view.selected_page(Some(gone), limit(1)),
        Err(StaleCursor { after: gone })
    );
}

/// A-118 Q4: a page holds 1 to 1,000 ids.
#[test]
fn a_page_holds_one_to_a_thousand_ids() {
    assert!(PageLimit::new(0).is_err());
    assert!(PageLimit::new(MAX_PAGE + 1).is_err());
    assert_eq!(PageLimit::new(1).map(PageLimit::get), Ok(1));
    assert_eq!(PageLimit::new(MAX_PAGE).map(PageLimit::get), Ok(MAX_PAGE));
}

/// A-108 A1: 2,500 of 3,000 rows selected, one outside, read in pages of
/// 1,000; the first page fills exactly as a 512-row scan ends.
#[test]
fn a_large_selection_pages_past_many_scans() {
    let mut jobs = Jobs::default();
    for number in 1..=3_000 {
        jobs.put(job(number, &format!("{number:04}")), Default::default());
    }
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    start(&mut jobs, &mut view, 3_000);
    let ids_in = |numbers: std::ops::RangeInclusive<u64>| {
        let listed: Vec<u64> = numbers.collect();
        ids(&listed)
    };
    select(&mut view, &jobs, Pick(SelectOp::Remove, ids_in(1..=24)));
    select(&mut view, &jobs, Pick(SelectOp::Remove, ids_in(1_024..=1_499)));
    assert_eq!(view.totals().count, 2_500);
    let most = limit(MAX_PAGE);
    let first = view.selected_page(None, most).expect("a page");
    let mut expected = vec![id(3_000)];
    expected.extend(span(25..=1_023));
    assert_eq!((first.ids, first.next), (expected, Some(id(1_023))));
    let second = view.selected_page(first.next, most).expect("a page");
    assert_eq!((second.ids, second.next), (span(1_500..=2_499), Some(id(2_499))));
    let third = view.selected_page(second.next, most).expect("a page");
    assert_eq!((third.ids, third.next), (span(2_500..=2_999), None));
}

/// T1-c (A-1.1) with the selection: under a frozen live sort, selected
/// jobs that leave in one batch keep their frozen order among the outside
/// rows whatever their readings now; one that matches again arrives
/// before every frozen member.
#[test]
fn outside_rows_under_a_live_sort_keep_their_frozen_order() {
    let mut jobs = lettered(4);
    let query = by_speed();
    let mut view = open(&query, &jobs);
    assert_eq!(view.rows(0, 9), ids_of(&[4, 3, 2, 1]));
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2, 4])));
    jobs.set_reading(id(2), at_speed(99));
    jobs.set_reading(id(4), at_speed(0));
    start(&mut jobs, &mut view, 2);
    start(&mut jobs, &mut view, 4);
    assert_eq!(view.rows(0, 9), ids_of(&[4, 2, 3, 1]));
    let _ = change(view.take());
    jobs.get_mut(id(4)).state = bw_core::job::State::Queued;
    view.refresh(jobs.seen(id(4), &query.filter));
    assert_eq!(view.rows(0, 9), ids_of(&[2, 4, 3, 1]));
    assert_eq!(view.outside_count(), 1);
    let (ops, _) = change(view.take());
    assert_eq!(ops, [Op::Move { from: 0, to: 1 }]);
}
