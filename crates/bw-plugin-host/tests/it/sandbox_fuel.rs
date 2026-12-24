//! Host work is taken off a call's fuel in the import that does it
//! (PLUGINS §3.2, A-78), so the guest code after it runs only on what is
//! left and a call ends at its budget, not past it. Fuel counts the
//! guest's instructions and the host's charges alone, so the outcome does
//! not depend on the schedule.

use crate::support::guest::{DATA, Guest, RESULT};
use crate::support::host::{Harness, request};
use crate::support::timing::backstop;
use bw_plugin_host::host::FaultKind;

const RESOLVE: &str = "resolver@1.0.0-rc.1|resolve";
const BUDGET: u64 = 1_000_000;

/// A guest that writes 100 log lines of 4 KiB, about half of [`BUDGET`]
/// (100 × (1,000 + 4,096) = 509,600), then spins `spins` times at some
/// 8 units of fuel each.
fn half_in_host_work_then(spins: u32) -> Vec<u8> {
    let line = "a".repeat(4096);
    let guest = Guest::new().data(DATA, &line);
    let write = guest.import("bitwire:plugin/log", "write");
    let body = format!(
        "(local $writes i32) (local $spins i32)\n\
         (loop (call {write} (i32.const 2) (i32.const {DATA}) (i32.const 4096))\n \
         (local.set $writes (i32.add (local.get $writes) (i32.const 1)))\n \
         (br_if 0 (i32.lt_u (local.get $writes) (i32.const 100))))\n\
         (loop (local.set $spins (i32.add (local.get $spins) (i32.const 1)))\n \
         (br_if 0 (i32.lt_u (local.get $spins) (i32.const {spins}))))\n \
         i32.const {RESULT}"
    );
    guest.body(RESOLVE, &body).build()
}

#[tokio::test]
async fn guest_code_after_host_work_runs_only_on_the_fuel_left() {
    // After the host work, some 300,000 units of spinning fit in what is
    // left and some 700,000 do not; were the host work only checked, not
    // taken, the guest would still have nearly all its budget for either.
    let harness = Harness::with_config(backstop(BUDGET));
    let mut within = harness
        .start(&half_in_host_work_then(37_500), "", &[])
        .await
        .expect("starts");
    let mut past = harness
        .start(&half_in_host_work_then(87_500), "", &[])
        .await
        .expect("starts");

    let answer = within.resolve(&request()).await;
    let fault = past
        .resolve(&request())
        .await
        .expect_err("out of fuel at its budget");

    assert!(answer.is_ok(), "{:?}", answer.err());
    assert_eq!(fault.kind, FaultKind::OutOfFuel, "{fault}");
}
