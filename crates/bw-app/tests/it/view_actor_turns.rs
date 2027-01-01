use std::time::Duration;

use bw_app::views::{SelectOp, Target, ViewOp, ViewOutbound};

use crate::support::view_actor::{FLUSH, Setup, Viewed, reply_to, start};
use crate::support::view_jobs::{by_name, id, lettered, numbered};
use crate::support::view_selecting::ids;
use crate::support::view_turns::{only_of, tell_updated, turns_held};

#[tokio::test(start_paused = true)]
async fn events_while_a_view_waits_its_turn_are_covered_by_its_read() {
    let (first, _holding) = turns_held(1_024).await;
    let mut waiting = first.beside(by_name(), (0, 3), 8).await;
    let mut second = first.stored(id(2)).await;
    "zz".clone_into(&mut second.source.name);
    first.put(vec![second]).await;
    tell_updated(&first, 2, 20);
    let reads = (first.state.member_reads(), first.state.match_reads());
    first.state.release();
    assert_eq!(waiting.opened().await.ids, [id(1), id(3), id(2)]);
    first.tick(FLUSH).await;
    first.tick(FLUSH).await;
    assert_eq!(waiting.drain(), Vec::new());
    let after = (first.state.member_reads(), first.state.match_reads());
    assert_eq!(after, (reads.0 + 1, reads.1));
}

/// The loss is before the view's read, which covers it.
#[tokio::test(start_paused = true)]
async fn a_loss_while_a_view_waits_its_turn_sends_no_reset() {
    let (first, _holding) = turns_held(1_024).await;
    let mut waiting = first.beside(by_name(), (0, 3), 8).await;
    tell_updated(&first, 2, 2_000);
    first.state.release();
    waiting.opened().await;
    first.tick(FLUSH).await;
    first.tick(FLUSH).await;
    assert_eq!(waiting.drain(), Vec::new());
}

#[tokio::test(start_paused = true)]
async fn twelve_views_waiting_through_5_000_events_each_read_whole_once() {
    let setup = Setup {
        backlog: 1_024,
        ..Setup::new(lettered(3).records().to_vec(), by_name(), (0, 3))
    };
    let mut first = start(setup).await;
    first.opened().await;
    let mut waiting = Vec::new();
    for _ in 0..12 {
        let mut view = first.beside(by_name(), (0, 3), 8).await;
        view.opened().await;
        waiting.push(view);
    }
    let _holding = held(&first).await;
    tell_updated(&first, 2, 2_000);
    first.tick(FLUSH).await;
    tell_updated(&first, 2, 5_000);
    first.state.release();
    for _ in 0..4 {
        first.tick(FLUSH).await;
    }
    for view in &mut waiting {
        let sent = view.drain();
        assert!(matches!(sent.as_slice(), [ViewOutbound::Reset(_)]), "{sent:?}");
    }
}

async fn held(first: &Viewed) -> Vec<Viewed> {
    first.state.hold_lists();
    let mut holding = Vec::new();
    for _ in 0..4 {
        holding.push(first.beside(only_of(&[1]), (0, 3), 8).await);
    }
    assert_eq!(first.state.reads_held(), 4);
    holding
}

#[tokio::test(start_paused = true)]
async fn a_job_an_update_leaves_out_is_read_again_after_its_turn() {
    let mut viewed = start(Setup::new(lettered(3).records().to_vec(), by_name(), (0, 3))).await;
    viewed.opened().await;
    let third = ViewOp::Select {
        op: SelectOp::Set,
        target: ids(&[3]),
    };
    viewed.ask(1, third).await;
    reply_to(viewed.recv().await, 1);
    let _held = held(&viewed).await;
    viewed.ask(2, ViewOp::Update(only_of(&[1, 2]))).await;
    let mut job = viewed.stored(id(3)).await;
    job.content.total_bytes = Some(50);
    viewed.change(job).await;
    viewed.state.release();
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!((reset.selection.count, reset.selection.total_bytes), (1, 50));
    reply_to(viewed.recv().await, 2);
    viewed.tick(FLUSH).await;
    viewed.tick(Duration::from_secs(1)).await;
    assert_eq!(viewed.drain(), Vec::new());
}

#[tokio::test(start_paused = true)]
async fn an_update_leaving_many_outside_jobs_does_not_read_whole_again() {
    let mut viewed = start(Setup::new(numbered(11_000).records().to_vec(), by_name(), (0, 3))).await;
    viewed.opened().await;
    let all = ViewOp::Select {
        op: SelectOp::Set,
        target: Target::All,
    };
    viewed.ask(1, all).await;
    reply_to(viewed.recv().await, 1);
    let _held = held(&viewed).await;
    viewed.ask(2, ViewOp::Update(only_of(&[1, 2]))).await;
    viewed.state.release();
    loop {
        match viewed.recv().await {
            ViewOutbound::Reply { request: 2, .. } => break,
            ViewOutbound::Reply { .. } => {}
            _ => {}
        }
    }
    let reads = viewed.state.member_reads();
    viewed.tick(FLUSH).await;
    viewed.tick(FLUSH).await;
    assert_eq!(viewed.drain(), Vec::new());
    assert_eq!(viewed.state.member_reads(), reads);
}
