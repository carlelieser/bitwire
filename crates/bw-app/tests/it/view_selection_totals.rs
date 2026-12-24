//! What a view's selection adds up to (A-10 (c), A-108 A2 and A5), when
//! a change tells it, and the selection read a page at a time (A-108 A1).

use bw_app::views::{Facts, SelectOp, SelectedPage, Target, Totals};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State};
use bw_core::ports::{Direction, JobOrder, SortBy};
use serde_json::{Value, json};

use crate::support::view_jobs::{Jobs, job};
use crate::support::view_selecting::{
    change, id, ids, ids_of, in_states, lettered, open, queued_by_name, range, select, start,
};

const CASES: &str = include_str!("../../../../api/selection-totals-cases.json");

/// Queues by the letters the cases file names them with.
const QUEUES: [(&str, QueueId); 2] = [("a", QueueId::from_parts(1, 1)), ("b", QueueId::from_parts(2, 2))];

fn by_name() -> JobOrder {
    JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    }
}

fn state_of(name: &str) -> State {
    let state: JobState = serde_json::from_value(json!(name)).expect("a state's name");
    match state {
        JobState::Queued => State::Queued,
        JobState::Active => State::Active,
        JobState::Complete => State::Complete,
        JobState::Paused => State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
        JobState::Failed => State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        }),
        other => panic!("no case is {other:?}"),
    }
}

/// The jobs of a case; one without `queue` is in queue `a`.
fn jobs_of(case: &Value) -> Jobs {
    let mut jobs = Jobs::default();
    let listed = case["jobs"].as_array().expect("jobs");
    for (number, fields) in (1..).zip(listed) {
        let mut record = job(number, &number.to_string());
        record.state = state_of(fields["state"].as_str().expect("a state"));
        record.total_bytes = fields["totalBytes"].as_u64();
        record.completed_bytes = fields["completedBytes"].as_u64().expect("bytes done");
        record.is_file_replaced = fields["fileReplaced"].as_bool().unwrap_or(false);
        let queue = fields["queue"].as_str().unwrap_or("a");
        record.queue = QUEUES.iter().find(|(name, _)| *name == queue).expect("a queue").1;
        jobs.put(record, Default::default());
    }
    jobs
}

/// `totals` as the cases file writes them.
fn written(totals: &Totals) -> Value {
    let letter = |queue: &QueueId| QUEUES.iter().find(|(_, id)| id == queue).expect("a queue").0;
    let states: Vec<Value> = totals
        .states
        .iter()
        .map(|(state, count)| json!({ "state": state, "count": count }))
        .collect();
    let queues = totals
        .queues
        .iter()
        .map(|(queue, count)| json!({ "id": letter(queue), "count": count }));
    json!({
        "completedBytes": totals.completed_bytes,
        "totalBytes": totals.total_bytes,
        "count": totals.count,
        "replacedCount": totals.replaced_count,
        "states": states,
        "queues": queues.collect::<Vec<Value>>(),
    })
}

fn expected(case: &Value) -> Value {
    let mut expected = case["expected"].clone();
    let in_view = case["expectedInView"].as_object().expect("expectedInView");
    let fields = expected.as_object_mut().expect("expected");
    fields.extend(in_view.clone());
    expected
}

#[test]
fn totals_add_up_as_the_cases_file_shows() {
    let cases: Vec<Value> = serde_json::from_str(CASES).expect("the file lists cases");
    for case in &cases {
        let about = case["about"].as_str().expect("about");
        let jobs = jobs_of(case);
        let mut view = open(&in_states(Vec::new(), by_name()), &jobs);
        let totals = select(&mut view, &jobs, (SelectOp::Set, Target::All));
        assert_eq!(written(&totals), expected(case), "{about}");
    }
}

/// A-108 A5: a selected job's new facts replace its old ones in the
/// totals; a change carries them only when they changed.
#[test]
fn totals_follow_the_selected_jobs_and_a_change_tells_them() {
    let mut jobs = lettered(3);
    for number in 1..=3 {
        jobs.get_mut(id(number)).total_bytes = Some(10);
    }
    let query = queued_by_name();
    let mut view = open(&query, &jobs);
    let totals = select(&mut view, &jobs, (SelectOp::Add, ids(&[1, 2])));
    assert_eq!((totals.total_bytes, totals.completed_bytes), (20, 0));
    jobs.get_mut(id(3)).completed_bytes = 4;
    view.refresh(jobs.seen(id(3), &query.filter));
    assert_eq!(view.take(), None);
    jobs.get_mut(id(1)).completed_bytes = 6;
    let second = jobs.get_mut(id(2));
    second.total_bytes = None;
    second.is_file_replaced = true;
    for number in [1, 2] {
        view.refresh(jobs.seen(id(number), &query.filter));
    }
    let (ops, selection) = change(view.take());
    assert!(ops.is_empty(), "{ops:?}");
    let selection = selection.expect("the totals changed");
    let sums = (
        selection.total_bytes,
        selection.completed_bytes,
        selection.replaced_count,
    );
    assert_eq!(sums, (10, 6, 1));
    assert_eq!(view.totals(), selection);
}

/// A-108 A1: the selected ids in the view's order, outside rows first,
/// a page at a time from the last id given.
#[test]
fn the_selection_pages_in_the_views_order() {
    let mut jobs = lettered(6);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, (SelectOp::Add, ids(&[2, 4, 5, 6])));
    start(&mut jobs, &mut view, 5);
    let page = |ids: &[u64], next: Option<u64>| SelectedPage {
        ids: ids_of(ids),
        next: next.map(id),
    };
    assert_eq!(view.selected_page(None, 2), page(&[5, 2], Some(2)));
    assert_eq!(view.selected_page(Some(id(2)), 2), page(&[4, 6], None));
    assert_eq!(view.selected_page(Some(id(6)), 2), page(&[], None));
    assert_eq!(view.selected_page(Some(id(99)), 2), page(&[], None));
}

/// A-108 A5: the view holds facts for selected jobs only, so a select
/// names the rows whose facts it needs, and leaves out one given none.
#[test]
fn a_select_names_the_facts_it_needs() {
    let jobs = lettered(3);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, (SelectOp::Add, ids(&[1])));
    assert_eq!(
        view.facts_wanted(SelectOp::Add, &ids(&[1, 2, 3])),
        ids_of(&[2, 3])
    );
    assert_eq!(view.facts_wanted(SelectOp::Toggle, &range(1, 2)), ids_of(&[2]));
    assert_eq!(view.facts_wanted(SelectOp::Remove, &ids(&[1, 2])), ids_of(&[]));
    let given = |job_id: JobId| (job_id == id(2)).then(|| Facts::of(jobs.get(job_id).expect("a job")));
    let totals = view.select(SelectOp::Add, &ids(&[2, 3]), given);
    assert_eq!(totals.count, 2);
    assert!(!view.is_selected(id(3)));
}
