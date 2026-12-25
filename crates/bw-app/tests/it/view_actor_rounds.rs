//! A view's actor reading its members in rounds while jobs change: a job
//! met on both sides of the cursor is held once, one the rounds miss comes
//! by its event, events lost between rounds send a reset, the store is
//! named at most 500 ids at once, past 10,000 jobs touched the view is
//! read whole once, and four views at most read whole at once
//! (ARCHITECTURE §9.4).

use bw_app::views::{Op, SelectOp, Target, ViewOp, ViewOutbound, ViewQuery, ViewReply};
use bw_core::ports::JobMatch;

use crate::support::view_actor::{FLUSH, Setup, Viewed, arrivals, progressed, reply_to, start};
use crate::support::view_jobs::{by_name, id, lettered, numbered, span};
use crate::support::within;

/// A view by name of jobs `000001` to `004100`, its second round held.
async fn second_round_held(window: (usize, usize), backlog: usize) -> Viewed {
    let jobs = numbered(4_100).records().to_vec();
    let setup = Setup {
        held_read: Some(2),
        backlog,
        ..Setup::new(jobs, by_name(), window)
    };
    let viewed = start(setup).await;
    viewed.state.read_held().await;
    viewed
}

async fn renamed(viewed: &Viewed, number: u64, name: &str) {
    let mut job = viewed.stored(id(number)).await;
    name.clone_into(&mut job.name);
    viewed.change(job).await;
}

/// B1: a job the first round read is renamed past the cursor before the
/// second round, which reads it again; the view holds it once, at its
/// later read.
#[tokio::test(start_paused = true)]
async fn a_job_moved_past_the_cursor_between_rounds_is_held_once() {
    let mut viewed = second_round_held((4_095, 5), 8_192).await;
    renamed(&viewed, 10, "zzz").await;
    viewed.state.release();
    let opened = viewed.opened().await;
    assert_eq!(opened.total, 4_100);
    assert_eq!(opened.ids, [id(4_097), id(4_098), id(4_099), id(4_100), id(10)]);
    viewed.tick(FLUSH).await;
    for message in viewed.drain() {
        let ViewOutbound::Changed(change) = message else {
            panic!("not a change: {message:?}");
        };
        assert_eq!((change.total, change.ops), (4_100, vec![]));
    }
}

/// B1: a job the second round would read is renamed behind the cursor, so
/// no round reads it; its event, taken in between the rounds, puts it in.
#[tokio::test(start_paused = true)]
async fn a_job_moved_behind_the_cursor_between_rounds_comes_by_its_event() {
    let mut viewed = second_round_held((0, 3), 8_192).await;
    renamed(&viewed, 4_050, "000000").await;
    viewed.state.release();
    assert_eq!(viewed.opened().await.total, 4_099);
    viewed.tick(FLUSH).await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not a change");
    };
    let joined = Op::Insert { at: 0, id: id(4_050) };
    assert_eq!((change.total, change.ops), (4_100, vec![joined]));
}

/// Events lost while the rounds read send a reset after the opening.
#[tokio::test(start_paused = true)]
async fn events_lost_during_the_read_rounds_send_a_reset() {
    let mut viewed = second_round_held((0, 3), 2).await;
    let (jobs, events) = arrivals(3);
    viewed.put(jobs).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    viewed.state.release();
    viewed.opened().await;
    viewed.tick(FLUSH).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!(reset.total, 4_103);
}

/// Events lost while a rebuild reads its rounds are lost after its read
/// began: another reset follows the rebuild's.
#[tokio::test(start_paused = true)]
async fn events_lost_during_a_rebuilds_rounds_send_a_second_reset() {
    let setup = Setup {
        backlog: 2,
        ..Setup::new(numbered(4_100).records().to_vec(), by_name(), (0, 3))
    };
    let mut viewed = start(setup).await;
    viewed.opened().await;
    let (jobs, events) = arrivals(6);
    viewed.put(jobs).await;
    viewed.state.hold_member_read(viewed.state.member_reads() + 2);
    events[..3].iter().for_each(|event| viewed.tell(event.clone()));
    viewed.tick(FLUSH).await;
    viewed.state.read_held().await;
    events[3..].iter().for_each(|event| viewed.tell(event.clone()));
    viewed.state.release();
    for _ in 0..2 {
        assert!(matches!(viewed.recv().await, ViewOutbound::Reset(_)));
        viewed.tick(FLUSH).await;
    }
}

/// N-d: a view of 600 jobs named by id names them to the store at most
/// 500 at once.
#[tokio::test(start_paused = true)]
async fn a_view_of_600_ids_names_them_500_at_once() {
    let mut viewed = start(Setup::new(numbered(600).records().to_vec(), by_name(), (0, 3))).await;
    viewed.opened().await;
    viewed.state.refuse_ids_over(500);
    let filter = JobMatch {
        ids: span(1..=600),
        ..JobMatch::default()
    };
    viewed
        .ask(1, ViewOp::Update(ViewQuery { filter, ..by_name() }))
        .await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    assert_eq!(reset.total, 600);
}

/// B2 (#471): with a store that binds at most 500 ids to a statement, 600
/// jobs touched at once are read in parts, and sent as one change.
#[tokio::test(start_paused = true)]
async fn the_store_is_named_at_most_500_ids_at_once() {
    let jobs = numbered(600).records().to_vec();
    let mut viewed = start(Setup::new(jobs.clone(), by_name(), (0, 600))).await;
    viewed.opened().await;
    viewed.state.refuse_ids_over(500);
    let (changed, events) = progressed(&jobs, 1);
    viewed.put(changed).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    viewed.tick(FLUSH).await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not a change");
    };
    assert_eq!((change.ops.len(), change.jobs.len()), (0, 600));
}

/// B2: 40,000 jobs touched at once read the view whole, once, and send a
/// reset; the next change goes as before.
#[tokio::test(start_paused = true)]
async fn past_10_000_touched_jobs_the_view_is_read_whole_once() {
    let jobs = numbered(40_000).records().to_vec();
    let setup = Setup {
        backlog: 65_536,
        ..Setup::new(jobs.clone(), by_name(), (0, 3))
    };
    let mut viewed = start(setup).await;
    viewed.opened().await;
    viewed.state.refuse_ids_over(500);
    let (changed, events) = progressed(&jobs, 1);
    viewed.put(changed).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    let before = (viewed.state.member_reads(), viewed.state.match_reads());
    viewed.tick(FLUSH).await;
    let ViewOutbound::Reset(reset) = viewed.recv().await else {
        panic!("not a reset");
    };
    let reads = (viewed.state.member_reads(), viewed.state.match_reads());
    assert_eq!((reset.total, reads), (40_000, (before.0 + 10, before.1)));
    let (changed, events) = progressed(&jobs[..1], 2);
    viewed.put(changed).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    viewed.tick(FLUSH).await;
    let ViewOutbound::Changed(change) = viewed.recv().await else {
        panic!("not a change");
    };
    assert_eq!((change.base, change.jobs.len()), (reset.version, 1));
}

/// A-121 Q3: 10,100 jobs change while a select-all's second round is
/// held, past the 10,000 it reads again by id; every round is read once
/// more, and the reply's totals are exact.
#[tokio::test(start_paused = true)]
async fn a_select_past_10_000_touched_jobs_reads_every_round_again() {
    let jobs = numbered(10_100).records().to_vec();
    let setup = Setup {
        backlog: 16_384,
        ..Setup::new(jobs.clone(), by_name(), (0, 0))
    };
    let mut viewed = start(setup).await;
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
    let (mut changed, events) = progressed(&jobs, 7);
    changed.iter_mut().for_each(|job| job.total_bytes = Some(10));
    viewed.put(changed).await;
    events.into_iter().for_each(|event| viewed.tell(event));
    viewed.state.release();
    let ViewReply::Selected { selection, .. } = reply_to(viewed.recv().await, 1) else {
        panic!("not a select's reply");
    };
    let sums = (selection.count, selection.total_bytes, selection.completed_bytes);
    assert_eq!(sums, (10_100, 101_000, 70_700));
}

/// A view of jobs `a` to `c`, then `count` more over the same store whose
/// reads of their members are held.
async fn opening_held(count: usize) -> (Viewed, Vec<Viewed>) {
    let mut first = start(Setup::new(lettered(3).records().to_vec(), by_name(), (0, 3))).await;
    first.opened().await;
    let opening = held_beside(&first, count).await;
    (first, opening)
}

/// `count` views opened beside `first`, their reads of their members held.
async fn held_beside(first: &Viewed, count: usize) -> Vec<Viewed> {
    first.state.hold_lists();
    let mut views = Vec::new();
    for _ in 0..count {
        views.push(first.beside(by_name(), (0, 3), 8).await);
    }
    views
}

/// S5: views read their members whole four at once; a fifth waits its
/// turn, and opens once one ends.
#[tokio::test(start_paused = true)]
async fn a_fifth_view_reading_whole_waits_for_one_of_four() {
    let (first, mut opening) = opening_held(5).await;
    assert_eq!(first.state.reads_held(), 4);
    first.state.release();
    for view in &mut opening {
        assert_eq!(view.opened().await.total, 3);
    }
}

/// S5: the views that read give their turns back, and a view closed while
/// it waits takes none: four views opened later read at once.
#[tokio::test(start_paused = true)]
async fn a_view_closed_while_it_waits_its_turn_gives_the_turn_back() {
    let (first, mut opening) = opening_held(5).await;
    let Viewed { handle, mut sent, .. } = opening.pop().expect("the fifth view");
    drop(handle);
    first.state.release();
    for view in &mut opening {
        view.opened().await;
    }
    loop {
        match within(sent.recv()).await {
            Some(Some(_)) => {}
            Some(None) => break,
            None => panic!("the closed view never ended"),
        }
    }
    let later = held_beside(&first, 4).await;
    assert_eq!(first.state.reads_held(), 4);
    first.state.release();
    for mut view in later {
        view.opened().await;
    }
}
