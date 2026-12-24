//! The sandbox's limits (PLUGINS §3.2, §5): each fixture breaks one and
//! the call ends in that fault, with the instance discarded. Timeouts run
//! on a manual clock the test moves, and fuel is the host's own count, so
//! nothing here waits on real time.

use std::time::Duration;

use crate::support::guest::{DATA, Guest, RESULT, byte, word};
use crate::support::host::{Harness, expire, request};
use crate::support::timing::{backstop, poll_once};
use bw_plugin_host::host::bindings::bitwire::plugin::types::PluginError;
use bw_plugin_host::host::{FaultKind, HostConfig};

const SPIN: &str = "(loop (br 0))\n unreachable";

#[tokio::test]
async fn a_well_behaved_resolver_answers() {
    let harness = Harness::new();
    let guest = Guest::new().body("resolver@1.0.0-rc.1|resolve", &format!("i32.const {RESULT}"));
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");

    let resolution = instance
        .resolve(&request())
        .await
        .expect("no fault")
        .expect("resolved");

    assert!(resolution.resources.is_empty());
    assert_eq!(resolution.title, None);
    assert!(!instance.is_discarded());
}

#[tokio::test]
async fn a_resolver_can_ask_for_input() {
    let harness = Harness::new();
    let body = format!(
        "{}{}{}{} i32.const {RESULT}",
        byte(RESULT, 1),
        byte(RESULT + 4, 5),
        word(RESULT + 8, DATA),
        word(RESULT + 12, 2)
    );
    let guest = Guest::new()
        .data(DATA, "{}")
        .body("resolver@1.0.0-rc.1|resolve", &body);
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");

    let answer = instance.resolve(&request()).await.expect("no fault");

    match answer {
        Err(PluginError::NeedsInput(form)) => assert_eq!(form, "{}"),
        other => panic!("expected needs-input, got {other:?}"),
    }
}

#[tokio::test]
async fn a_trap_discards_the_instance() {
    let harness = Harness::new();
    let mut instance = harness
        .start(&Guest::new().build(), "", &[])
        .await
        .expect("starts");

    let fault = instance
        .resolve(&request())
        .await
        .expect_err("the dummy resolve traps");

    assert_eq!(fault.kind, FaultKind::Trap);
    assert!(instance.is_discarded());
    let again = instance.resolve(&request()).await.expect_err("discarded");
    assert_eq!(again.kind, FaultKind::Discarded);
}

#[tokio::test]
async fn a_call_that_never_returns_times_out_on_the_engine_clock() {
    let harness = Harness::new();
    let guest = Guest::new().body("resolver@1.0.0-rc.1|resolve", SPIN);
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");
    let request = request();

    // The clock moves only once the call waits on its 10 s timeout.
    let answer = {
        let mut resolve = std::pin::pin!(instance.resolve(&request));
        assert!(poll_once(&mut resolve).await.is_pending(), "the call yields");
        expire(&harness.clock, Duration::from_secs(10));
        resolve.await
    };

    assert_eq!(answer.expect_err("timed out").kind, FaultKind::Timeout);
    assert!(instance.is_discarded());
}

#[tokio::test]
async fn a_call_dropped_before_it_settles_discards_its_instance() {
    // Were the guest run again, it would spin to its small fuel budget
    // and end out of fuel.
    let harness = Harness::with_config(backstop(4_000_000));
    let guest = Guest::new().body("resolver@1.0.0-rc.1|resolve", SPIN);
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");
    let request = request();
    {
        let mut resolve = std::pin::pin!(instance.resolve(&request));
        assert!(poll_once(&mut resolve).await.is_pending(), "the call yields");
    }

    let is_discarded = instance.is_discarded();
    let again = instance.resolve(&request).await;

    assert!(is_discarded, "the cut-off call discarded the instance");
    assert_eq!(again.expect_err("discarded").kind, FaultKind::Discarded);
}

#[tokio::test]
async fn the_manifest_timeout_is_capped_at_the_kind_maximum() {
    let harness = Harness::new();
    let guest = Guest::new().body("resolver@1.0.0-rc.1|resolve", SPIN);
    let tail = "[limits]\ntimeout = \"30m\"";
    let mut instance = harness.start(&guest.build(), tail, &[]).await.expect("starts");
    let request = request();

    let mut resolve = std::pin::pin!(instance.resolve(&request));
    assert!(poll_once(&mut resolve).await.is_pending(), "the call yields");
    expire(&harness.clock, Duration::from_secs(60));

    assert_eq!(resolve.await.expect_err("timed out").kind, FaultKind::Timeout);
}

#[tokio::test]
async fn a_call_out_of_fuel_faults() {
    let config = HostConfig {
        fuel_per_call: 1_000_000,
        yield_interval: 10_000,
    };
    let harness = Harness::with_config(config);
    let guest = Guest::new().body("resolver@1.0.0-rc.1|resolve", SPIN);
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");

    let fault = instance.resolve(&request()).await.expect_err("out of fuel");

    assert_eq!(fault.kind, FaultKind::OutOfFuel);
}

/// A resolver that grows its memory by `pages` of 64 KiB once.
fn growing(pages: u32) -> Vec<u8> {
    let grow = format!("(drop (memory.grow (i32.const {pages})))\n i32.const {RESULT}");
    Guest::new().body("resolver@1.0.0-rc.1|resolve", &grow).build()
}

#[tokio::test]
async fn memory_grows_within_the_limit_and_faults_past_it() {
    let harness = Harness::new();
    let tail = "[limits]\nmemory = \"2MiB\"";
    let mut within = harness.start(&growing(16), tail, &[]).await.expect("starts");
    let mut past = harness.start(&growing(48), tail, &[]).await.expect("starts");

    let grown = within.resolve(&request()).await;
    let fault = past.resolve(&request()).await.expect_err("memory limit");

    assert!(grown.is_ok(), "1 MiB more stays within 2 MiB");
    assert_eq!(fault.kind, FaultKind::MemoryLimit, "3 MiB more passes it");
    assert!(past.is_discarded());
}

#[tokio::test]
async fn a_failing_init_leaves_no_instance() {
    let harness = Harness::new();
    let body = format!(
        "{}{}{} i32.const {RESULT}",
        byte(RESULT, 1),
        word(RESULT + 4, DATA),
        word(RESULT + 8, 2)
    );
    let guest = Guest::new()
        .data(DATA, "no")
        .body("lifecycle@1.0.0-rc.1|init", &body);

    let fault = harness
        .start(&guest.build(), "", &[])
        .await
        .err()
        .expect("init refused");

    assert_eq!(fault.kind, FaultKind::InitFailed);
    assert_eq!(fault.message, "no");
}
