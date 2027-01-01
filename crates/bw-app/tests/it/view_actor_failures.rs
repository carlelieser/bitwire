use std::time::Duration;

use bw_app::views::{Unsent, ViewOp, ViewOutbound, ViewReply, ViewRequest};

use crate::support::view_actor::{FLUSH, Setup, Viewed, reply_to, start};
use crate::support::view_jobs::{by_name, by_speed, id, lettered, numbered, span};
use crate::support::{SENTINEL, idle, within};

const MILLI: Duration = Duration::from_millis(1);

async fn failing(fraction: f64, failures: usize) -> Viewed {
    let setup = Setup {
        fraction,
        ..Setup::new(lettered(1).records().to_vec(), by_name(), (0, 1))
    };
    let mut viewed = start(setup).await;
    viewed.opened().await;
    viewed.state.fail_next_view_reads(failures);
    let mut job = viewed.stored(id(1)).await;
    job.content.completed_bytes = 1;
    viewed.change(job).await;
    viewed
}

fn reads(viewed: &Viewed) -> usize {
    viewed.state.member_reads() + viewed.state.match_reads()
}

async fn tried_after(viewed: &Viewed, waits: &[u64]) {
    for wait in waits {
        let before = reads(viewed);
        viewed.tick(Duration::from_millis(wait - 1)).await;
        assert_eq!(reads(viewed), before, "read again before {wait} ms");
        viewed.tick(MILLI).await;
        assert_eq!(reads(viewed), before + 1, "not read again at {wait} ms");
    }
}

#[tokio::test(start_paused = true)]
async fn failed_reads_are_tried_again_after_waits_doubling_to_30_seconds() {
    let mut viewed = failing(0.0, 12).await;
    viewed.tick(FLUSH).await;
    let waits = [
        100, 200, 400, 800, 1_600, 3_200, 6_400, 12_800, 25_600, 30_000, 30_000, 30_000,
    ];
    tried_after(&viewed, &waits).await;
    assert!(matches!(viewed.recv().await, ViewOutbound::Reset(_)));
    let lines = viewed.logged();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].contains("after 12"), "{lines:?}");
    assert!(lines.iter().all(|line| !line.contains(SENTINEL)), "{lines:?}");
}

/// Jitter keeps views that fail together from trying again together.
#[tokio::test(start_paused = true)]
async fn the_wait_after_a_failed_read_takes_its_jitter_from_the_randomness() {
    let mut viewed = failing(0.5, 2).await;
    viewed.tick(FLUSH).await;
    tried_after(&viewed, &[75, 150]).await;
    assert!(matches!(viewed.recv().await, ViewOutbound::Reset(_)));
}

#[tokio::test(start_paused = true)]
async fn a_request_while_reads_fail_waits_for_the_next_try() {
    let mut viewed = failing(0.0, 2).await;
    viewed.tick(FLUSH).await;
    let before = reads(&viewed);
    viewed.ask(1, ViewOp::Window { offset: 0, count: 1 }).await;
    let reply = reply_to(viewed.recv().await, 1);
    assert!(matches!(reply, ViewReply::Window { .. }), "{reply:?}");
    assert_eq!(reads(&viewed), before);
    tried_after(&viewed, &[100, 200]).await;
    assert!(matches!(viewed.recv().await, ViewOutbound::Reset(_)));
}

#[tokio::test(start_paused = true)]
async fn a_window_whose_jobs_cannot_be_read_is_sent_again_as_a_reset() {
    let mut viewed = start(Setup::new(numbered(20).records().to_vec(), by_name(), (0, 5))).await;
    viewed.opened().await;
    viewed.state.fail_next_view_reads(1);
    viewed.ask(1, ViewOp::Window { offset: 10, count: 5 }).await;
    let reply = reply_to(viewed.recv().await, 1);
    assert!(matches!(reply, ViewReply::Failed(_)), "{reply:?}");
    viewed.tick(FLUSH).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!(
        (reset.offset, reset.ids, reset.jobs.len()),
        (10, span(11..=15), 5)
    );
}

#[tokio::test(start_paused = true)]
async fn a_panicked_actor_ends_its_view_with_one_line() {
    let setup = Setup {
        is_panicking: true,
        ..Setup::new(lettered(2).records().to_vec(), by_speed(), (0, 2))
    };
    let mut viewed = start(setup).await;
    assert_eq!(within(viewed.sent.recv()).await, Some(None));
    let op = ViewOp::Window { offset: 0, count: 1 };
    let sent = viewed.handle.send(ViewRequest { id: 1, op });
    assert_eq!(sent.unwrap_err(), Unsent::Ended);
    idle().await;
    let lines = viewed.logged();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("panicked"), "{lines:?}");
}
