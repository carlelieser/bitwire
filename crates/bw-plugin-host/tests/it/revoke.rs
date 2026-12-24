//! A revoke reaches a call already in flight (PLUGINS §4): the next import
//! the running instance makes is refused. The call stops in `kv.get` at
//! the store's gate, the test revokes while it waits there, and only then
//! opens the gate, so the order is the gate's, not the scheduler's.

use crate::support::guest::{DATA, Guest, RESULT, SCRATCH, byte};
use crate::support::host::{Harness, request};
use bw_core::plugin::Capability;
use bw_plugin_host::broker::Grants;
use bw_plugin_host::host::bindings::bitwire::plugin::types::PluginError;

/// Where the key sits, past the value at `DATA`.
const KEY: u32 = 2200;

/// `kv.get("k")`, then `kv.set("k", "v")`, answering `retry-after(n)` with
/// the set's `host-error` case `n`, or an empty resolution when it stored.
fn get_then_set() -> Guest {
    let guest = Guest::new().data(KEY, "k").data(DATA, "v");
    let get = guest.import("bitwire:plugin/kv", "get");
    let set = guest.import("bitwire:plugin/kv", "set");
    let body = format!(
        "(call {get} (i32.const {KEY}) (i32.const 1) (i32.const {SCRATCH}))\n\
         (call {set} (i32.const {KEY}) (i32.const 1) (i32.const {DATA}) (i32.const 1) (i32.const 0) (i32.const 0) (i32.const {SCRATCH}))\n\
         i32.const {SCRATCH}\n i32.load8_u\n (if (then {}{} i32.const {} i32.const {SCRATCH} i32.load8_u offset=4 i32.store))\n \
         i32.const {RESULT}",
        byte(RESULT, 1),
        byte(RESULT + 4, 2),
        RESULT + 8
    );
    guest.body("resolver@1.0.0-rc.1|resolve", &body)
}

#[tokio::test]
async fn a_revoke_refuses_the_next_import_of_a_running_call() {
    let harness = Harness::gated();
    let grants = Grants::new(&[Capability::Storage]);
    let tail = "[capabilities]\nstorage = {}";
    let mut instance = harness
        .start_granted(&get_then_set().build(), tail, &grants)
        .await
        .expect("starts");
    let request = request();

    let revoke = async {
        harness.gate.reached().await;
        grants.revoke(Capability::Storage);
        harness.gate.open();
    };
    let mut resolve = std::pin::pin!(instance.resolve(&request));
    let answer = tokio::select! {
        biased;
        answer = &mut resolve => answer,
        () = revoke => resolve.await,
    };

    match answer.expect("no fault") {
        Err(PluginError::RetryAfter(case)) => assert_eq!(case, 0, "host-error.denied"),
        other => panic!("the set after the revoke was not refused: {other:?}"),
    }
}
