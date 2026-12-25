//! A view's actor serving requests: the window a reset carries, the
//! facts a select reads while events go on (A-135 Q1, A-121 Q3), and the
//! readings a live sort opens by.

use std::collections::HashMap;
use std::time::Duration;

use bw_app::views::{SelectOp, Target, ViewOp, ViewOutbound, ViewReply};
use bw_core::ports::{DomainEvent, JobRecord, StatePort};

use crate::support::view_actor::{FLUSH, Setup, Viewed, reply_to, start};
use crate::support::view_jobs::{at_speed, by_name, by_speed, id, job, lettered, numbered, span};

/// A-135 Q1: a reset still pending when the window moves is sent first,
/// over the new window, and the window's reply follows at its version.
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

/// The totals of a select's reply.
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
    first.total_bytes = Some(10);
    first.completed_bytes = done;
    viewed.change(first).await;
}

/// A-121 Q3: a job the first round read changes before the last round
/// ends; the reply's totals hold its new facts, and a later event keeps
/// them exact.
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

/// A sort by speed opens by the engine's readings of the jobs now.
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
