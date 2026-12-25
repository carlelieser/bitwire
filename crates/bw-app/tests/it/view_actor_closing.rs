//! A view closed by its client, by dropping its handle: the actor sees the
//! close before anything else, so it ends at once, sends nothing after it,
//! serves none of the requests still queued, and gives up its place in
//! the turns to read whole (ARCHITECTURE §9.4).

use bw_app::views::{SelectOp, Target, ViewOp, ViewRequest};

use crate::support::view_actor::{FLUSH, Setup, Viewed, start};
use crate::support::view_jobs::{by_name, id, lettered, numbered};
use crate::support::view_turns::{only_of, sent_until_ended, turns_held};

/// S7: a view closed while it waits its turn ends at once, reads nothing,
/// and gives up its place: the view behind it reads, and it alone.
#[tokio::test(start_paused = true)]
async fn a_view_closed_while_it_waits_its_turn_gives_up_its_place() {
    let (first, _holding) = turns_held(1_024).await;
    let Viewed { handle, mut sent, .. } = first.beside(by_name(), (0, 3), 8).await;
    let mut behind = first.beside(by_name(), (0, 3), 8).await;
    drop(handle);
    assert_eq!(sent_until_ended(&mut sent).await, Vec::new());
    let reads = first.state.member_reads();
    first.state.release();
    behind.opened().await;
    first.tick(FLUSH).await;
    assert_eq!(first.state.member_reads(), reads + 1);
}

/// S7: a view closed while it serves a select, with three windows queued,
/// sends nothing after the close, not even the select's reply, and serves
/// none of the windows: their jobs are never read.
#[tokio::test(start_paused = true)]
async fn a_view_closed_with_requests_queued_serves_none_of_them() {
    let mut viewed = start(Setup::new(numbered(20).records().to_vec(), by_name(), (0, 5))).await;
    viewed.opened().await;
    viewed.state.hold_next_read_of(id(1));
    let all = ViewOp::Select {
        op: SelectOp::Set,
        target: Target::All,
    };
    viewed.ask(1, all).await;
    for (request, offset) in [(2, 5), (3, 10), (4, 15)] {
        let op = ViewOp::Window { offset, count: 5 };
        viewed
            .handle
            .send(ViewRequest { id: request, op })
            .expect("taken");
    }
    let reads = viewed.state.job_reads();
    drop(viewed.handle);
    viewed.state.release();
    assert_eq!(sent_until_ended(&mut viewed.sent).await, Vec::new());
    assert_eq!(viewed.state.job_reads(), reads);
}

/// S7: a view closed while an update reads its members, with a changed
/// update queued, sends nothing more and never reads the queued one's.
#[tokio::test(start_paused = true)]
async fn a_changed_update_queued_at_the_close_is_never_read() {
    let mut viewed = start(Setup::new(lettered(3).records().to_vec(), by_name(), (0, 3))).await;
    viewed.opened().await;
    viewed.state.hold_lists();
    viewed.ask(1, ViewOp::Update(only_of(&[1]))).await;
    let op = ViewOp::Update(only_of(&[2]));
    viewed.handle.send(ViewRequest { id: 2, op }).expect("taken");
    let reads = viewed.state.member_reads();
    drop(viewed.handle);
    viewed.state.release();
    assert_eq!(sent_until_ended(&mut viewed.sent).await, Vec::new());
    assert_eq!(viewed.state.member_reads(), reads);
}
