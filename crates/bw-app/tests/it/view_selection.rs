//! The selection and the outside rows (A-1, A-1.1 T1-a, b, c and d,
//! A-10 (c)): selected jobs that stop matching are shown first, in the
//! order they left, and every position counts them first.

use bw_app::views::{Emitted, Op, SelectIds, SelectOp, Target};
use bw_core::job::{JobState, State};
use bw_core::ports::{Direction, JobOrder, SortBy};

use crate::support::view_jobs::{id, job, lettered, open};
use crate::support::view_selecting::{
    Pick, change, counts, ids, ids_of, in_states, queued_by_name, range, select, start,
};

/// T1-c with the selection: a selected member that stops matching goes
/// to the top, shown first; an unselected one leaves.
#[test]
fn a_selected_member_that_stops_matching_is_shown_first() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[3])));
    assert_eq!(view.take(), None);
    start(&mut jobs, &mut view, 3);
    start(&mut jobs, &mut view, 2);
    let (ops, selection) = change(view.take());
    assert_eq!(ops, [Op::Move { from: 2, to: 0 }, Op::Remove { at: 2 }]);
    assert_eq!(selection.as_ref().map(counts), Some((1, 0, 1)));
    assert_eq!(view.rows(0, 9), ids_of(&[3, 1, 4]));
    assert_eq!((view.outside_count(), view.total()), (1, 2));
}

/// A-10 (c): jobs that leave in one batch enter `outside` in the order
/// they had in the view; a later batch's go after them.
#[test]
fn jobs_leaving_together_keep_their_order_among_the_outside_rows() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    start(&mut jobs, &mut view, 3);
    start(&mut jobs, &mut view, 1);
    let (ops, _) = change(view.take());
    assert_eq!(ops, [Op::Move { from: 2, to: 0 }, Op::Move { from: 1, to: 0 }]);
    start(&mut jobs, &mut view, 2);
    let (ops, selection) = change(view.take());
    assert!(ops.is_empty(), "{ops:?}");
    assert_eq!(selection.as_ref().map(counts), Some((4, 1, 3)));
    assert_eq!(view.rows(0, 9), ids_of(&[1, 3, 2, 4]));
    assert_eq!(view.outside_count(), 3);
}

#[test]
fn an_outside_row_that_matches_again_rejoins_at_its_key() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2])));
    start(&mut jobs, &mut view, 2);
    view.take();
    jobs.get_mut(id(2)).state = State::Queued;
    view.refresh(jobs.seen(id(2), &queued_by_name().filter));
    let (ops, selection) = change(view.take());
    assert_eq!(ops, [Op::Move { from: 0, to: 1 }]);
    assert_eq!(selection.as_ref().map(counts), Some((1, 1, 0)));
    assert_eq!(view.rows(0, 9), ids_of(&[1, 2, 3, 4]));
    assert!(view.is_selected(id(2)));
}

/// T1-b: removing a job that is outside takes it out of `outside` and of
/// the selection in one change, and nothing about it is sent again.
#[test]
fn removing_an_outside_job_takes_it_out_of_the_selection_at_once() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2, 3])));
    start(&mut jobs, &mut view, 2);
    view.take();
    jobs.remove(id(2));
    view.refresh(jobs.seen(id(2), &queued_by_name().filter));
    let (ops, selection) = change(view.take());
    assert_eq!(ops, [Op::Remove { at: 0 }]);
    assert_eq!(selection.as_ref().map(counts), Some((1, 1, 0)));
    view.refresh(jobs.seen(id(2), &queued_by_name().filter));
    assert_eq!(view.take(), None);
}

/// T1-d `deselectOutside`: deselecting an outside row takes it out of
/// the view; the reply tells the selection.
#[test]
fn deselecting_an_outside_row_takes_it_out_of_the_view() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2])));
    start(&mut jobs, &mut view, 2);
    view.take();
    let totals = select(&mut view, &jobs, Pick(SelectOp::Remove, ids(&[2])));
    assert_eq!(counts(&totals), (0, 0, 0));
    assert_eq!(change(view.take()), (vec![Op::Remove { at: 0 }], None));
    assert_eq!(view.rows(0, 9), ids_of(&[1, 3, 4]));
}

/// T1-d `selectRangeAcrossOutside` (M11): a range is the rows between
/// its two jobs in the view's order when it is read, outside rows too,
/// so a job that came in between since the click is in it.
#[test]
fn a_range_spans_outside_rows_and_members_by_their_ids() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[3])));
    start(&mut jobs, &mut view, 3);
    view.take();
    jobs.put(job(5, "0"), Default::default());
    view.refresh(jobs.seen(id(5), &queued_by_name().filter));
    let totals = select(&mut view, &jobs, Pick(SelectOp::Add, range(1, 3)));
    assert_eq!(counts(&totals), (3, 2, 1));
    assert_eq!(view.rows(0, 3), ids_of(&[3, 5, 1]));
    assert!(view.is_selected(id(5)) && view.is_selected(id(1)));
    assert!(!view.is_selected(id(2)));
}

/// A-10 (c): a range whose end is not in the view selects nothing and
/// leaves the selection as it was, even for `set`.
#[test]
fn a_range_whose_end_is_not_in_the_view_selects_nothing() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2])));
    jobs.remove(id(4));
    view.refresh(jobs.seen(id(4), &queued_by_name().filter));
    for end in [4, 99] {
        let totals = select(&mut view, &jobs, Pick(SelectOp::Set, range(1, end)));
        assert_eq!(counts(&totals), (1, 1, 0), "an end of {end}");
    }
    assert!(view.is_selected(id(2)) && !view.is_selected(id(1)));
}

/// A-10 (c): ids the view holds neither as members nor as outside rows
/// are ignored, a job the store has among them; each id counts once.
#[test]
fn ids_the_view_does_not_hold_are_ignored() {
    let mut jobs = lettered(4);
    jobs.get_mut(id(4)).state = State::Active;
    let mut view = open(&queued_by_name(), &jobs);
    let totals = select(&mut view, &jobs, Pick(SelectOp::Set, ids(&[1, 4, 99, 1])));
    assert_eq!(counts(&totals), (1, 1, 0));
    assert!(!view.is_selected(id(4)));
}

#[test]
fn an_ids_target_names_one_to_a_thousand_jobs() {
    let thousand: Vec<u64> = (1..=1_000).collect();
    assert!(SelectIds::new(ids_of(&thousand)).is_ok());
    for count in [0, 1_001] {
        let numbers: Vec<u64> = (1..=count).collect();
        let refused = SelectIds::new(ids_of(&numbers)).expect_err("out of bounds");
        assert_eq!(refused.count, usize::try_from(count).expect("small"));
    }
}

/// `"all"` is every member; `set` deselects the rest, and an outside row
/// it deselects leaves the view.
#[test]
fn set_all_selects_every_member_and_drops_the_outside_rows() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[2])));
    start(&mut jobs, &mut view, 2);
    view.take();
    let totals = select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    assert_eq!(counts(&totals), (3, 3, 0));
    assert_eq!(change(view.take()), (vec![Op::Remove { at: 0 }], None));
    let totals = select(&mut view, &jobs, Pick(SelectOp::Set, Target::None));
    assert_eq!(counts(&totals), (0, 0, 0));
}

#[test]
fn toggle_turns_each_row_of_its_target_over() {
    let jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[1, 2])));
    let totals = select(&mut view, &jobs, Pick(SelectOp::Toggle, range(3, 2)));
    assert_eq!(counts(&totals), (2, 2, 0));
    let selected: Vec<bool> = (1..=4).map(|number| view.is_selected(id(number))).collect();
    assert_eq!(selected, [true, false, true, false]);
}

/// A-10 (c) and A-45: ops and the window count the outside rows first;
/// an outside row in the window whose job changed is told as changed.
#[test]
fn positions_count_the_outside_rows_first() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    assert_eq!(view.set_window(0, 2).closed, None);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[3])));
    start(&mut jobs, &mut view, 3);
    jobs.put(job(5, "ab"), Default::default());
    view.refresh(jobs.seen(id(5), &queued_by_name().filter));
    let expected_ops = [Op::Move { from: 2, to: 0 }, Op::Insert { at: 2, id: id(5) }];
    match view.take() {
        Some(Emitted::Changed { ops, entered, .. }) => {
            assert_eq!((ops, entered), (expected_ops.to_vec(), ids_of(&[3])));
        }
        other => panic!("not a change: {other:?}"),
    }
    assert_eq!(view.rows(1, 2), ids_of(&[1, 5]));
    let moved = view.set_window(0, 3);
    assert_eq!((moved.ids, moved.entered), (ids_of(&[3, 1, 5]), ids_of(&[5])));
    jobs.get_mut(id(3)).completed_bytes = 9;
    view.refresh(jobs.seen(id(3), &queued_by_name().filter));
    match view.take() {
        Some(Emitted::Changed { ops, changed, .. }) => assert_eq!((ops, changed), (vec![], ids_of(&[3]))),
        other => panic!("not a change: {other:?}"),
    }
}

/// T1-a: a new query keeps the selection. Selected jobs it does not match
/// go outside after those already there, in their order in the view;
/// outside jobs it matches rejoin the members. A reset carries the
/// selection.
#[test]
fn a_new_query_keeps_the_selection_and_its_outside_rows() {
    let mut jobs = lettered(4);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[1, 2, 3])));
    start(&mut jobs, &mut view, 3);
    view.take();
    let order = JobOrder {
        by: SortBy::Name,
        direction: Direction::Descending,
    };
    for (state, rows, outside) in [
        (JobState::Complete, [3, 1, 2], 3),
        (JobState::Active, [1, 2, 3], 2),
    ] {
        let query = in_states(vec![state], order);
        assert!(view.update(query.clone(), &jobs.members(&query.filter)));
        let Some(Emitted::Reset { selection, .. }) = view.take() else {
            panic!("no reset for {state:?}");
        };
        assert_eq!(counts(&selection), (3, 3 - outside, outside), "{state:?}");
        assert_eq!(view.rows(0, 9), ids_of(&rows), "{state:?}");
    }
}
