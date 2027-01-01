use bw_app::views::{Emitted, Facts, Seen, SelectOp, Target, Totals, TotalsNews, View, ViewQuery, ViewSort};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobRecord};
use bw_core::search::SearchText;
use serde_json::{Value, json};

use crate::support::view_jobs::{Jobs, id, job, lettered, open};
use crate::support::view_selecting::{
    Pick, counts, ids, ids_of, in_states, name_order, queued_by_name, range, select,
};

const CASES: &str = include_str!("../../../../api/selection-totals-cases.json");

const QUEUES: [(&str, QueueId); 2] = [("a", QueueId::from_parts(1, 1)), ("b", QueueId::from_parts(2, 2))];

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

fn jobs_of(case: &Value) -> Jobs {
    let mut jobs = Jobs::default();
    let listed = case["jobs"].as_array().expect("jobs");
    for (number, fields) in (1..).zip(listed) {
        let mut record = job(number, &number.to_string());
        record.status.state = state_of(fields["state"].as_str().expect("a state"));
        record.content.total_bytes = fields["totalBytes"].as_u64();
        record.content.completed_bytes = fields["completedBytes"].as_u64().expect("bytes done");
        record.placement.is_file_replaced = fields["fileReplaced"].as_bool().unwrap_or(false);
        let queue = fields["queue"].as_str().unwrap_or("a");
        record.queue = QUEUES.iter().find(|(name, _)| *name == queue).expect("a queue").1;
        jobs.put(record, Default::default());
    }
    jobs
}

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
        let mut view = open(&in_states(Vec::new(), name_order()), &jobs);
        let totals = select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
        assert_eq!(written(&totals), expected(case), "{about}");
    }
}

fn sized() -> (Jobs, View) {
    let mut jobs = lettered(3);
    for number in 1..=3 {
        let job = jobs.get_mut(id(number));
        job.content.total_bytes = Some(number * 10);
        job.queue = QUEUES[0].1;
    }
    let mut view = open(&every_job(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    (jobs, view)
}

fn every_job() -> ViewQuery {
    in_states(Vec::new(), name_order())
}

fn whole(
    bytes: (u64, u64),
    replaced_count: u64,
    states: &[(JobState, u64)],
    queues: &[(usize, u64)],
) -> Totals {
    let count = states.iter().map(|(_, count)| count).sum();
    Totals {
        count,
        match_count: count,
        outside_count: 0,
        total_bytes: bytes.0,
        completed_bytes: bytes.1,
        replaced_count,
        states: states.to_vec(),
        queues: queues.iter().map(|(at, count)| (QUEUES[*at].1, *count)).collect(),
    }
}

fn told(view: &mut View) -> (Totals, TotalsNews) {
    match view.take() {
        Some(Emitted::Changed { selection, news, .. }) => (selection, news),
        other => panic!("not a change: {other:?}"),
    }
}

fn refresh(view: &mut View, jobs: &Jobs, number: u64) {
    view.refresh(jobs.seen(id(number), &JobMatch::default()));
}

#[test]
fn the_totals_follow_each_change_to_the_selected_jobs() {
    let (mut jobs, mut view) = sized();
    let queued = JobState::Queued;
    assert_eq!(view.totals(), whole((60, 0), 0, &[(queued, 3)], &[(0, 3)]));
    jobs.get_mut(id(1)).status.state = State::Active;
    refresh(&mut view, &jobs, 1);
    let states = [(queued, 2), (JobState::Active, 1)];
    assert_eq!(told(&mut view).0, whole((60, 0), 0, &states, &[(0, 3)]));
    jobs.get_mut(id(2)).queue = QUEUES[1].1;
    refresh(&mut view, &jobs, 2);
    assert_eq!(told(&mut view).0, whole((60, 0), 0, &states, &[(0, 2), (1, 1)]));
    jobs.get_mut(id(3)).placement.is_file_replaced = true;
    refresh(&mut view, &jobs, 3);
    assert_eq!(told(&mut view).0, whole((60, 0), 1, &states, &[(0, 2), (1, 1)]));
    let totals = select(&mut view, &jobs, Pick(SelectOp::Remove, ids(&[2])));
    let states = [(queued, 1), (JobState::Active, 1)];
    assert_eq!(totals, whole((40, 0), 1, &states, &[(0, 2)]));
    jobs.get_mut(id(3)).content.completed_bytes = 5;
    let query = ViewQuery {
        sort: ViewSort::Stored(JobOrder {
            direction: Direction::Descending,
            ..name_order()
        }),
        ..every_job()
    };
    assert!(view.update(query.clone(), &jobs.members(&query.filter)));
    let expected = whole((40, 5), 1, &states, &[(0, 2)]);
    match view.take() {
        Some(Emitted::Reset { selection, .. }) => assert_eq!(selection, expected),
        other => panic!("not a reset: {other:?}"),
    }
}

#[test]
fn each_field_of_the_totals_is_news_of_its_kind() {
    let (mut jobs, mut view) = sized();
    assert_eq!(view.totals_news(), TotalsNews::None);
    jobs.get_mut(id(1)).content.completed_bytes = 4;
    refresh(&mut view, &jobs, 1);
    assert_eq!(view.totals_news(), TotalsNews::BytesOnly);
    assert_eq!(told(&mut view), (view.totals(), TotalsNews::BytesOnly));
    jobs.get_mut(id(1)).content.total_bytes = Some(11);
    refresh(&mut view, &jobs, 1);
    assert_eq!(view.totals_news(), TotalsNews::BytesOnly);
    let edits: [fn(&mut JobRecord); 3] = [
        |job| job.status.state = State::Active,
        |job| job.queue = QUEUES[1].1,
        |job| job.placement.is_file_replaced = true,
    ];
    for edit in edits {
        let _ = view.take();
        edit(jobs.get_mut(id(2)));
        jobs.get_mut(id(1)).content.completed_bytes += 1;
        refresh(&mut view, &jobs, 1);
        refresh(&mut view, &jobs, 2);
        assert_eq!(told(&mut view), (view.totals(), TotalsNews::Other));
    }
    view.refresh(Seen::Gone(id(3)));
    assert_eq!(view.totals_news(), TotalsNews::Other);
    assert_eq!(told(&mut view).0.count, 2);
    assert_eq!(view.totals_news(), TotalsNews::None);
}

#[test]
fn a_selected_job_leaving_by_its_name_is_news() {
    let mut jobs = lettered(3);
    let filter = JobMatch {
        text: Some(SearchText::parse("a").expect("a short query")),
        ..JobMatch::default()
    };
    let query = ViewQuery {
        filter: filter.clone(),
        ..every_job()
    };
    let mut view = open(&query, &jobs);
    let before = select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    assert_eq!(counts(&before).2, 0);
    jobs.get_mut(id(1)).source.name = "zz".to_owned();
    view.refresh(jobs.seen(id(1), &filter));
    assert_eq!(view.totals_news(), TotalsNews::Other);
    let (count, members, _) = counts(&before);
    assert_eq!(counts(&told(&mut view).0), (count, members - 1, 1));
}

/// Byte sums are cut to `u64::MAX` only when read, so sizes the store can hold
/// never overflow them.
#[test]
fn byte_sums_past_u64_are_read_as_u64_max() {
    let mut jobs = lettered(3);
    let most = u64::try_from(i64::MAX).expect("fits");
    for number in 1..=3 {
        let job = jobs.get_mut(id(number));
        job.content.total_bytes = Some(most);
        job.content.completed_bytes = most;
    }
    let mut view = open(&queued_by_name(), &jobs);
    let totals = select(&mut view, &jobs, Pick(SelectOp::Set, Target::All));
    assert_eq!((totals.total_bytes, totals.completed_bytes), (u64::MAX, u64::MAX));
    let totals = select(&mut view, &jobs, Pick(SelectOp::Remove, ids(&[1, 2])));
    assert_eq!((totals.total_bytes, totals.completed_bytes), (most, most));
}

/// The view holds facts for selected jobs only, so a select names the rows whose
/// facts it needs.
#[test]
fn a_select_names_the_facts_it_needs() {
    let jobs = lettered(3);
    let mut view = open(&queued_by_name(), &jobs);
    select(&mut view, &jobs, Pick(SelectOp::Add, ids(&[1])));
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
