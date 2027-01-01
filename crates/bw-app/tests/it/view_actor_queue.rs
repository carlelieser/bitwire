use bw_app::views::{PageLimit, SelectOp, Unsent, ViewOp, ViewOutbound, ViewQuery, ViewReply, ViewRequest};
use bw_core::job::{JobState, PauseReason, State};
use bw_core::ports::{JobMatch, StatePort};

use crate::support::view_actor::{FLUSH, Setup, Viewed, arrivals, reply_to, start};
use crate::support::view_jobs::{by_name, id, lettered, numbered};
use crate::support::view_selecting::ids;
use crate::support::{idle, within};

async fn stalled() -> Viewed {
    let jobs = lettered(3).records().to_vec();
    let setup = Setup {
        room: 1,
        ..Setup::new(jobs, by_name(), (0, 3))
    };
    start(setup).await
}

async fn renamed(viewed: &Viewed, number: u64, name: &str) {
    let mut job = viewed
        .state
        .inner
        .job(id(number))
        .await
        .expect("a read")
        .expect("the job");
    job.source.name = name.to_owned();
    viewed.change(job).await;
}

fn page() -> ViewOp {
    ViewOp::Selected {
        after: None,
        limit: PageLimit::new(1).expect("a page of one"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_holds_one_reset_then_the_replies_in_order() {
    let mut viewed = stalled().await;
    renamed(&viewed, 1, "aa").await;
    viewed.tick(FLUSH).await;
    for request in 1..=16 {
        let sent = viewed.handle.send(ViewRequest {
            id: request,
            op: page(),
        });
        sent.expect("waits its turn");
    }
    let refused = viewed.handle.send(ViewRequest { id: 17, op: page() });
    assert_eq!(refused.unwrap_err(), Unsent::Busy);
    let (jobs, events) = arrivals(5_000);
    viewed.put(jobs).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    idle().await;
    assert_eq!(viewed.events.len(), 0, "the actor took every event in");
    viewed.tick(FLUSH).await;
    viewed.opened().await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!(reset.total, 5_003);
    for request in 1..=16 {
        let reply = reply_to(viewed.recv().await, request);
        assert!(matches!(reply, ViewReply::Page(Ok(_))), "{reply:?}");
    }
    idle().await;
    assert_eq!(viewed.drain(), vec![]);
}

#[tokio::test(start_paused = true)]
async fn a_change_held_by_a_full_queue_goes_once_there_is_room() {
    let mut viewed = stalled().await;
    renamed(&viewed, 1, "d").await;
    viewed.tick(FLUSH).await;
    viewed.opened().await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not a change");
    };
    assert_eq!((change.base, change.version), (1, 2));
    assert_eq!(change.jobs.iter().map(|job| job.id).collect::<Vec<_>>(), [id(1)]);
}

#[tokio::test(start_paused = true)]
async fn dropping_the_handle_ends_the_view() {
    let mut viewed = start(Setup::new(lettered(2).records().to_vec(), by_name(), (0, 2))).await;
    viewed.opened().await;
    let Viewed { handle, mut sent, .. } = viewed;
    drop(handle);
    let ended = within(sent.recv()).await;
    assert_eq!(ended, Some(None));
}

#[tokio::test(start_paused = true)]
async fn a_view_closed_while_its_queue_is_full_drops_what_it_held() {
    let viewed = stalled().await;
    renamed(&viewed, 1, "d").await;
    viewed.tick(FLUSH).await;
    let Viewed { handle, mut sent, .. } = viewed;
    drop(handle);
    idle().await;
    let opening = sent.recv().await.expect("the opening reply");
    assert!(matches!(opening, ViewOutbound::Reply { request: 0, .. }));
    assert_eq!(within(sent.recv()).await, Some(None));
}

#[tokio::test(start_paused = true)]
async fn a_closed_connection_ends_the_view() {
    let mut viewed = start(Setup::new(lettered(2).records().to_vec(), by_name(), (0, 2))).await;
    viewed.opened().await;
    viewed.sent.close();
    renamed(&viewed, 1, "c").await;
    viewed.tick(FLUSH).await;
    let sent = viewed.handle.send(ViewRequest { id: 1, op: page() });
    assert_eq!(sent.unwrap_err(), Unsent::Ended);
}

#[tokio::test(start_paused = true)]
async fn lost_events_send_a_reset() {
    let setup = Setup {
        backlog: 2,
        ..Setup::new(numbered(3).records().to_vec(), by_name(), (0, 3))
    };
    let mut viewed = start(setup).await;
    viewed.opened().await;
    let (jobs, events) = arrivals(3);
    viewed.put(jobs).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    viewed.tick(FLUSH).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!((reset.version, reset.total), (2, 6));
    assert_eq!(reset.ids, [id(1), id(2), id(3)]);
}

#[tokio::test(start_paused = true)]
async fn outside_rows_are_read_again_after_lost_events() {
    let filter = JobMatch {
        states: vec![JobState::Queued],
        ..JobMatch::default()
    };
    let setup = Setup {
        backlog: 2,
        ..Setup::new(
            lettered(3).records().to_vec(),
            ViewQuery { filter, ..by_name() },
            (0, 3),
        )
    };
    let mut viewed = start(setup).await;
    viewed.opened().await;
    let third_only = ViewOp::Select {
        op: SelectOp::Set,
        target: ids(&[3]),
    };
    viewed.ask(1, third_only).await;
    reply_to(viewed.recv().await, 1);
    let mut third = viewed.stored(id(3)).await;
    third.status.state = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    viewed.change(third.clone()).await;
    viewed.tick(FLUSH).await;
    assert!(matches!(viewed.recv().await, ViewOutbound::Changed(_)));
    third.content.total_bytes = Some(50);
    viewed.change(third).await;
    renamed(&viewed, 1, "e").await;
    renamed(&viewed, 2, "f").await;
    viewed.tick(FLUSH).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!((reset.outside_count, reset.selection.total_bytes), (1, 50));
}
