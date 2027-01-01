use std::time::Duration;

use bw_app::views::{Changed, SelectOp, ViewOp, ViewOutbound};
use bw_core::ports::{DomainEvent, JobRecord, StatePort};

use crate::support::idle;
use crate::support::view_actor::{FLUSH, Setup, Viewed, progressed, reply_to, start};
use crate::support::view_jobs::{by_name, id, lettered, numbered};
use crate::support::view_selecting::ids;

const SECOND: Duration = Duration::from_secs(1);

async fn third_selected() -> Viewed {
    let jobs = lettered(3).records().to_vec();
    let mut viewed = start(Setup::new(jobs, by_name(), (0, 1))).await;
    viewed.opened().await;
    let op = ViewOp::Select {
        op: SelectOp::Set,
        target: ids(&[3]),
    };
    viewed.ask(1, op).await;
    reply_to(viewed.recv().await, 1);
    viewed
}

async fn progress(viewed: &Viewed, completed: u64) {
    let mut job = third(viewed).await;
    job.content.total_bytes = Some(100);
    job.content.completed_bytes = completed;
    viewed.put(vec![job]).await;
    viewed.tell(DomainEvent::JobProgress {
        job: id(3),
        completed_bytes: completed,
        total_bytes: Some(100),
        bytes_per_second: 1,
        connections: 1,
        verified_bytes: None,
    });
}

async fn third(viewed: &Viewed) -> JobRecord {
    let job = viewed.state.inner.job(id(3)).await;
    job.expect("a read").expect("the third job")
}

async fn first_resized(viewed: &Viewed) {
    let mut job = viewed
        .state
        .inner
        .job(id(1))
        .await
        .expect("a read")
        .expect("job a");
    job.content.total_bytes = Some(7);
    viewed.change(job).await;
}

fn only_change(viewed: &mut Viewed) -> Changed {
    match viewed.drain().as_slice() {
        [ViewOutbound::Changed(change)] => change.clone(),
        other => panic!("not one change: {other:?}"),
    }
}

fn completed(change: &Changed) -> u64 {
    change.selection.as_ref().expect("the totals").completed_bytes
}

#[tokio::test(start_paused = true)]
async fn fifty_progress_events_in_a_second_send_one_change() {
    let mut viewed = third_selected().await;
    for done in 1..=50 {
        progress(&viewed, done).await;
        viewed.tick(Duration::from_millis(20)).await;
    }
    viewed.tick(Duration::from_millis(200)).await;
    let change = only_change(&mut viewed);
    assert_eq!((&change.ops, &change.jobs), (&vec![], &vec![]));
    assert_eq!(completed(&change), 50);
}

#[tokio::test(start_paused = true)]
async fn bytes_news_alone_goes_out_a_second_after_the_flush() {
    let mut viewed = third_selected().await;
    progress(&viewed, 5).await;
    viewed.tick(FLUSH).await;
    viewed.tick(SECOND - Duration::from_millis(1)).await;
    assert_eq!(viewed.drain(), vec![]);
    viewed.tick(Duration::from_millis(1)).await;
    assert_eq!(completed(&only_change(&mut viewed)), 5);
}

#[tokio::test(start_paused = true)]
async fn a_row_change_during_the_hold_goes_at_once_with_the_totals() {
    let mut viewed = third_selected().await;
    progress(&viewed, 5).await;
    viewed.tick(FLUSH).await;
    first_resized(&viewed).await;
    viewed.tick(FLUSH).await;
    let change = only_change(&mut viewed);
    assert_eq!(change.jobs.iter().map(|job| job.id).collect::<Vec<_>>(), [id(1)]);
    assert_eq!(completed(&change), 5);
    viewed.tick(2 * SECOND).await;
    assert_eq!(viewed.drain(), vec![]);
}

#[tokio::test(start_paused = true)]
async fn bytes_news_after_a_row_change_waits_its_second() {
    let mut viewed = third_selected().await;
    first_resized(&viewed).await;
    viewed.tick(FLUSH).await;
    assert_eq!(only_change(&mut viewed).selection, None);
    progress(&viewed, 5).await;
    viewed.tick(FLUSH).await;
    viewed.tick(SECOND - Duration::from_millis(1)).await;
    assert_eq!(viewed.drain(), vec![]);
    viewed.tick(Duration::from_millis(1)).await;
    let change = only_change(&mut viewed);
    assert_eq!((&change.ops, &change.jobs), (&vec![], &vec![]));
    assert_eq!(completed(&change), 5);
}

#[tokio::test(start_paused = true)]
async fn a_flood_of_events_does_not_hold_back_a_flush_that_is_due() {
    let jobs = numbered(2_001).records().to_vec();
    let mut viewed = start(Setup::new(jobs.clone(), by_name(), (0, 2_001))).await;
    viewed.opened().await;
    let (changed, mut events) = progressed(&jobs, 1);
    viewed.put(changed).await;
    let rest = events.split_off(1);
    events.into_iter().for_each(|event| viewed.tell(event));
    idle().await;
    viewed.clock.advance(FLUSH);
    rest.into_iter().for_each(|event| viewed.tell(event));
    idle().await;
    let ViewOutbound::Changed(first) = viewed.recv().await else {
        panic!("not a change");
    };
    assert!(first.jobs.len() < 2_001, "the flush waited for the flood");
    viewed.tick(FLUSH).await;
    let ViewOutbound::Changed(next) = viewed.recv().await else {
        panic!("not a change");
    };
    assert_eq!(first.jobs.len() + next.jobs.len(), 2_001);
}

#[tokio::test(start_paused = true)]
async fn a_progress_event_that_changes_no_record_sends_nothing() {
    let mut viewed = third_selected().await;
    viewed.tell(DomainEvent::JobProgress {
        job: id(1),
        completed_bytes: 0,
        total_bytes: None,
        bytes_per_second: 5,
        connections: 1,
        verified_bytes: Some(3),
    });
    viewed.tick(FLUSH).await;
    viewed.tick(SECOND).await;
    assert_eq!(viewed.drain(), vec![]);
}
