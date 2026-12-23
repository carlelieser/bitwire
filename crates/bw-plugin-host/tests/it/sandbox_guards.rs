//! The guards a call cannot outrun (ADR-0005, PLUGINS §3.2, §5): the
//! epoch ticker ends a call at its timeout however little fuel it spends
//! per unit of time, host work is charged as fuel, tables count against
//! the memory budget, and the store's resources, random bytes, instances
//! and stack are bounded. Each fixture whose guard is missing ends another
//! way (out of fuel, or succeeding), so a broken guard fails the test and
//! never hangs it. Ticks come only from the test (`ManualTicks`) and the
//! timeout only from its clock, so the tests run alike on any schedule.

use std::future::Future;
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use crate::support::guest::{DATA, Guest, RESULT};
use crate::support::host::{Harness, request};
use crate::support::with_items;
use bw_plugin_host::host::{FaultKind, HostConfig, MAX_RESOURCES};

const RESOLVE: &str = "resolver@1.0.0-rc.1|resolve";
const TIMEOUT: Duration = Duration::from_secs(10);

/// Fuel that ends a guest long before its timeout could, were nothing to
/// make it yield: with no fuel yields between, only epochs do.
fn backstop(fuel: u64) -> HostConfig {
    HostConfig {
        fuel_per_call: fuel,
        yield_interval: fuel,
    }
}

/// Ticks delivered, each answered by a yield, before the clock moves.
const TICKS: usize = 3;

/// Polls `call` once.
async fn poll_once<F: Future + Unpin>(call: &mut F) -> Poll<F::Output> {
    std::future::poll_fn(|context| Poll::Ready(Pin::new(&mut *call).poll(context))).await
}

/// Runs `guest`'s `resolve` one tick at a time: after each tick the call
/// must have yielded before the next is delivered. Then the clock moves
/// past the timeout and one more tick must end the call. A guest that does
/// not yield at a tick runs on to its fuel backstop, so a missing guard
/// fails the test at that tick and never hangs it.
async fn timed(harness: &Harness, guest: Guest) -> FaultKind {
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");
    let request = request();
    let mut resolve = std::pin::pin!(instance.resolve(&request));
    for tick in 0..=TICKS {
        if let Poll::Ready(answer) = poll_once(&mut resolve).await {
            let ended = answer.err().map(|fault| fault.kind);
            panic!("the call ended at tick {tick} without yielding: {ended:?}");
        }
        harness.ticks.tick();
    }
    harness.expire(TIMEOUT).await;
    match poll_once(&mut resolve).await {
        Poll::Ready(answer) => answer.expect_err("the call cannot return").kind,
        Poll::Pending => panic!("the call runs on past its timeout"),
    }
}

#[tokio::test]
async fn a_memory_copy_loop_stops_at_its_timeout() {
    // 4M fuel is some 650,000 copies of 32 KiB: were the guest not to
    // yield at a tick, it would run that far and end out of fuel.
    let harness = Harness::with_config(backstop(4_000_000));
    let copy = "(loop (memory.copy (i32.const 0) (i32.const 32768) (i32.const 32768)) (br 0))\n unreachable";

    let kind = timed(&harness, Guest::new().body(RESOLVE, copy)).await;

    assert_eq!(kind, FaultKind::Timeout);
}

#[tokio::test]
async fn a_host_import_loop_stops_at_its_timeout() {
    let harness = Harness::with_config(backstop(20_000_000));
    let guest = Guest::new();
    let poll = guest.import("bitwire:plugin/progress", "is-cancelled");
    let body = format!("(loop (drop (call {poll})) (br 0))\n unreachable");

    let kind = timed(&harness, guest.body(RESOLVE, &body)).await;

    assert_eq!(kind, FaultKind::Timeout);
}

#[tokio::test]
async fn the_ticker_runs_only_while_a_call_is_in_flight() {
    let harness = Harness::new();
    let guest = Guest::new().body(RESOLVE, "(loop (br 0))\n unreachable");
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");
    assert!(!harness.host.is_ticking(), "idle after init");
    let request = request();

    let watch = async {
        harness
            .clock
            .sleeping(|sleeper| sleeper.due - sleeper.started == TIMEOUT)
            .await;
        let is_ticking = harness.host.is_ticking();
        harness.clock.advance(TIMEOUT);
        is_ticking
    };
    let mut resolve = std::pin::pin!(instance.resolve(&request));
    let (answer, was_ticking) = tokio::select! {
        biased;
        answer = &mut resolve => (answer, false),
        is_ticking = watch => (resolve.await, is_ticking),
    };

    assert_eq!(answer.expect_err("timed out").kind, FaultKind::Timeout);
    assert!(was_ticking, "ticking during the call");
    assert!(!harness.host.is_ticking(), "stopped once the call ended");
}

#[tokio::test]
async fn host_work_is_charged_as_fuel_by_the_byte() {
    // 200 lines of 4 KiB: 200 host calls cost 200,000 fuel, their bytes
    // 819,200 more, past the 600,000 the call has.
    let harness = Harness::with_config(backstop(600_000));
    let line = "a".repeat(4096);
    let guest = Guest::new().data(DATA, &line);
    let write = guest.import("bitwire:plugin/log", "write");
    let body = format!(
        "(local i32)\n(loop (call {write} (i32.const 2) (i32.const {DATA}) (i32.const 4096))\n \
         (local.set 1 (i32.add (local.get 1) (i32.const 1)))\n (br_if 0 (i32.lt_u (local.get 1) (i32.const 200))))\n \
         i32.const {RESULT}"
    );
    let mut instance = harness
        .start(&guest.body(RESOLVE, &body).build(), "", &[])
        .await
        .expect("starts");

    let fault = instance.resolve(&request()).await.expect_err("out of fuel");

    assert_eq!(fault.kind, FaultKind::OutOfFuel);
}

#[tokio::test]
async fn tables_count_against_the_memory_budget() {
    let harness = Harness::new();
    let tail = "[limits]\nmemory = \"2MiB\"";
    let grow = |elements: u32| {
        let body =
            format!("(drop (table.grow $extra (ref.null func) (i32.const {elements})))\n i32.const {RESULT}");
        let guest = Guest::new()
            .field("(table $extra 0 funcref)")
            .body(RESOLVE, &body);
        guest.build()
    };
    let mut within = harness.start(&grow(100_000), tail, &[]).await.expect("starts");
    let mut past = harness.start(&grow(300_000), tail, &[]).await.expect("starts");

    assert!(within.resolve(&request()).await.is_ok(), "800 KB of table fits");
    let fault = past.resolve(&request()).await.expect_err("2.4 MB does not");
    assert_eq!(fault.kind, FaultKind::MemoryLimit);
}

#[tokio::test]
async fn all_memories_of_a_store_count_together() {
    let harness = Harness::new();
    let tail = "[limits]\nmemory = \"2MiB\"";
    let body = format!(
        "(drop (memory.grow (i32.const 16)))\n (drop (memory.grow $second (i32.const 24)))\n i32.const {RESULT}"
    );
    let guest = Guest::new().field("(memory $second 0)").body(RESOLVE, &body);
    let mut instance = harness.start(&guest.build(), tail, &[]).await.expect("starts");

    let fault = instance
        .resolve(&request())
        .await
        .expect_err("1 + 1.5 MiB pass 2 MiB");

    assert_eq!(fault.kind, FaultKind::MemoryLimit);
}

#[tokio::test]
async fn a_store_holds_a_bounded_number_of_resources() {
    let harness = Harness::new();
    let guest = Guest::new();
    let stdout = guest.import("wasi:cli/stdout", "get-stdout");
    let count = MAX_RESOURCES + 1;
    let body = format!(
        "(local i32)\n(loop (drop (call {stdout}))\n \
         (local.set 1 (i32.add (local.get 1) (i32.const 1)))\n (br_if 0 (i32.lt_u (local.get 1) (i32.const {count}))))\n \
         i32.const {RESULT}"
    );
    let mut instance = harness
        .start(&guest.body(RESOLVE, &body).build(), "", &[])
        .await
        .expect("starts");

    let fault = instance.resolve(&request()).await.expect_err("the table is full");

    assert_eq!(fault.kind, FaultKind::Trap);
}

/// `resolve` asking WASI for `len` random bytes, with room for them.
fn random(len: u32) -> Vec<u8> {
    let guest = Guest::new();
    let get = guest.import("wasi:random/random", "get-random-bytes");
    let body = format!(
        "(drop (memory.grow (i32.const 2)))\n (call {get} (i64.const {len}) (i32.const {DATA}))\n i32.const {RESULT}"
    );
    guest.body(RESOLVE, &body).build()
}

#[tokio::test]
async fn random_bytes_are_bounded_per_call() {
    let harness = Harness::new();
    let mut within = harness.start(&random(65_536), "", &[]).await.expect("starts");
    let mut past = harness.start(&random(65_537), "", &[]).await.expect("starts");

    assert!(within.resolve(&request()).await.is_ok(), "64 KiB is allowed");
    let fault = past.resolve(&request()).await.expect_err("one byte more traps");
    assert_eq!(fault.kind, FaultKind::Trap);
}

#[tokio::test]
async fn a_component_with_too_many_instances_does_not_start() {
    let harness = Harness::new();
    let base = Guest::new().body(RESOLVE, &format!("i32.const {RESULT}")).build();
    let extra = "(core instance (instantiate $bw_empty))\n".repeat(70);
    let component = with_items(&base, &format!("(core module $bw_empty)\n{extra}"));

    let fault = harness.start(&component, "", &[]).await.err().expect("refused");

    assert_eq!(fault.kind, FaultKind::Instantiate);
}

#[tokio::test]
async fn unbounded_recursion_traps() {
    let harness = Harness::new();
    let guest = Guest::new()
        .field("(func $deep (call $deep))")
        .body(RESOLVE, &format!("call $deep\n i32.const {RESULT}"));
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");

    let fault = instance.resolve(&request()).await.expect_err("stack overflow");

    assert_eq!(fault.kind, FaultKind::Trap);
    assert!(instance.is_discarded());
}

#[test]
fn shared_and_64_bit_memories_are_refused() {
    let harness = Harness::new();
    for memory in ["(memory $shared 1 1 shared)", "(memory $wide i64 1)"] {
        let component = Guest::new().field(memory).build();

        assert!(harness.compile(&component).is_err(), "{memory} is refused");
    }
    assert!(harness.compile(&Guest::new().build()).is_ok());
}
