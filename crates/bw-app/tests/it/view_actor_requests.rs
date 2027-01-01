use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::time::Duration;

use bw_app::views::{
    LiveBy, LiveSort, PageLimit, SelectOp, Target, ViewOp, ViewOutbound, ViewQuery, ViewReply, ViewSort,
};
use bw_core::ports::{Direction, DomainEvent, JobMatch, JobRecord, StatePort};

use crate::support::view_actor::{FLUSH, Setup, Viewed, progressed, reply_to, start};
use crate::support::view_jobs::{at_speed, by_name, by_speed, id, job, lettered, numbered, span};

#[tokio::test(start_paused = true)]
async fn a_reset_the_window_closes_carries_the_new_window() {
    let mut viewed = start(Setup::new(numbered(20).records().to_vec(), by_name(), (0, 5))).await;
    viewed.opened().await;
    let arrived: Vec<JobRecord> = (1..=1_001)
        .map(|number| job(100 + number, &format!("z{number:05}")))
        .collect();
    let ids: Vec<_> = arrived.iter().map(|job| (job.id, job.queue)).collect();
    viewed.put(arrived).await;
    for (job, queue) in ids {
        viewed.tell(DomainEvent::JobAdded { job, queue });
    }
    viewed.ask(1, ViewOp::Window { offset: 10, count: 5 }).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset first");
    };
    assert_eq!((reset.offset, reset.ids.clone()), (10, span(11..=15)));
    let reply = reply_to(viewed.recv().await, 1);
    let ViewReply::Window {
        version, offset, ids, ..
    } = reply
    else {
        panic!("not the window's reply: {reply:?}");
    };
    assert_eq!((version, offset, ids), (reset.version, 10, span(11..=15)));
}

fn totals(reply: ViewReply) -> (u64, u64) {
    let ViewReply::Selected { selection, .. } = reply else {
        panic!("not a select's reply: {reply:?}");
    };
    (selection.total_bytes, selection.completed_bytes)
}

async fn sized(viewed: &Viewed, done: u64) {
    let mut first = viewed
        .state
        .inner
        .job(id(1))
        .await
        .expect("a read")
        .expect("the first job");
    first.content.total_bytes = Some(10);
    first.content.completed_bytes = done;
    viewed.change(first).await;
}

#[tokio::test(start_paused = true)]
async fn select_all_reads_again_the_jobs_touched_during_its_rounds() {
    let mut viewed = start(Setup::new(numbered(4_100).records().to_vec(), by_name(), (0, 0))).await;
    viewed.opened().await;
    viewed.state.hold_next_read_of(id(4_050));
    let all = ViewOp::Select {
        op: SelectOp::Set,
        target: Target::All,
    };
    viewed
        .handle
        .send(bw_app::views::ViewRequest { id: 1, op: all })
        .expect("taken");
    viewed.state.read_held().await;
    sized(&viewed, 7).await;
    viewed.state.release();
    assert_eq!(totals(reply_to(viewed.recv().await, 1)), (10, 7));
    sized(&viewed, 9).await;
    viewed.tick(FLUSH).await;
    viewed.tick(Duration::from_secs(1)).await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not a change");
    };
    let selection = change.selection.expect("the totals");
    assert_eq!(
        (selection.count, selection.total_bytes, selection.completed_bytes),
        (4_100, 10, 9)
    );
}

#[tokio::test(start_paused = true)]
async fn a_live_sort_opens_by_the_readings() {
    let readings = HashMap::from([
        (id(1), at_speed(30)),
        (id(2), at_speed(10)),
        (id(3), at_speed(20)),
    ]);
    let setup = Setup {
        readings,
        ..Setup::new(lettered(3).records().to_vec(), by_speed(), (0, 3))
    };
    let mut viewed = start(setup).await;
    assert_eq!(viewed.opened().await.ids, [id(1), id(3), id(2)]);
}

#[tokio::test(start_paused = true)]
async fn a_speed_sort_puts_the_jobs_with_no_reading_last() {
    for (direction, measured) in [
        (Direction::Descending, [id(3), id(2)]),
        (Direction::Ascending, [id(2), id(3)]),
    ] {
        let readings = HashMap::from([(id(2), at_speed(10)), (id(3), at_speed(20))]);
        let live = LiveSort {
            by: LiveBy::Speed,
            direction,
        };
        let query = ViewQuery {
            sort: ViewSort::Live(live),
            ..by_speed()
        };
        let setup = Setup {
            readings,
            ..Setup::new(lettered(4).records().to_vec(), query, (0, 4))
        };
        let mut viewed = start(setup).await;
        let ids = viewed.opened().await.ids;
        assert_eq!(ids, [measured[0], measured[1], id(4), id(1)], "{direction:?}");
    }
}

fn only(numbers: RangeInclusive<u64>) -> ViewQuery {
    let filter = JobMatch {
        ids: span(numbers),
        ..JobMatch::default()
    };
    ViewQuery { filter, ..by_name() }
}

#[tokio::test(start_paused = true)]
async fn an_update_sends_its_reset_before_its_reply() {
    let mut viewed = start(Setup::new(lettered(3).records().to_vec(), by_name(), (0, 3))).await;
    viewed.opened().await;
    viewed.ask(1, ViewOp::Update(only(1..=1))).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset first");
    };
    let ViewReply::Updated { version } = reply_to(viewed.recv().await, 1) else {
        panic!("not the update's reply");
    };
    assert_eq!((reset.ids, version), (vec![id(1)], reset.version));
}

#[tokio::test(start_paused = true)]
async fn a_reset_after_the_list_shrank_clamps_its_window() {
    let mut viewed = start(Setup::new(numbered(300).records().to_vec(), by_name(), (200, 50))).await;
    viewed.opened().await;
    viewed.ask(1, ViewOp::Update(only(1..=100))).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!((reset.offset, reset.ids), (50, span(51..=100)));
    reply_to(viewed.recv().await, 1);
    let (changed, events) = progressed(&[viewed.stored(id(60)).await], 1);
    viewed.put(changed).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    viewed.tick(FLUSH).await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not a change");
    };
    assert_eq!(change.jobs.iter().map(|job| job.id).collect::<Vec<_>>(), [id(60)]);
}

#[tokio::test(start_paused = true)]
async fn a_select_after_an_event_answers_at_the_change_it_sends_first() {
    let all = ViewOp::Select {
        op: SelectOp::Set,
        target: Target::All,
    };
    let (version, reply) = asked_after_a_change(all).await;
    let ViewReply::Selected { version: at, .. } = reply else {
        panic!("not the select's reply");
    };
    assert_eq!(at, version);
}

#[tokio::test(start_paused = true)]
async fn a_page_of_the_selection_after_an_event_goes_after_the_change() {
    let limit = PageLimit::new(1).expect("a page of one");
    let (_, reply) = asked_after_a_change(ViewOp::Selected { after: None, limit }).await;
    assert!(matches!(reply, ViewReply::Page(Ok(_))), "{reply:?}");
}

#[tokio::test(start_paused = true)]
async fn an_update_that_changes_nothing_answers_at_the_change_it_sends_first() {
    let (version, reply) = asked_after_a_change(ViewOp::Update(by_name())).await;
    assert_eq!(reply, ViewReply::Updated { version });
}

async fn asked_after_a_change(op: ViewOp) -> (u64, ViewReply) {
    let mut viewed = start(Setup::new(lettered(3).records().to_vec(), by_name(), (0, 3))).await;
    viewed.opened().await;
    let mut first = viewed.stored(id(1)).await;
    "d".clone_into(&mut first.source.name);
    viewed.change(first).await;
    viewed.ask(1, op).await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not the change first");
    };
    (change.version, reply_to(viewed.recv().await, 1))
}

#[tokio::test(start_paused = true)]
async fn matching_keeps_to_the_views_own_ids() {
    let mut viewed = start(Setup::new(lettered(3).records().to_vec(), only(1..=2), (0, 3))).await;
    assert_eq!(viewed.opened().await.total, 2);
    let mut third = viewed.stored(id(3)).await;
    "aa".clone_into(&mut third.source.name);
    viewed.change(third).await;
    viewed.tick(FLUSH).await;
    viewed.tick(Duration::from_secs(1)).await;
    assert_eq!(viewed.drain(), vec![]);
}
