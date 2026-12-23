//! What a plugin's import calls cost the host (PLUGINS §5): the bytes one
//! call may lift out of the guest, the bytes its host work handles, and
//! the handles the component model holds for it, each bounded.

use crate::support::guest::{DATA, Guest, RESULT, SCRATCH};
use crate::support::host::{Harness, NOW, id, request};
use crate::support::with_items;
use bw_core::plugin::Capability;
use bw_core::ports::{KvEntry, KvKey, KvWrite, PluginStatePort};
use bw_plugin_host::host::{Fault, FaultKind, HostConfig, MAX_IMPORT_ARGUMENT_BYTES, MAX_RESOURCES};
use wasmtime::Trap;

const RESOLVE: &str = "resolver@1.0.0-rc.1|resolve";

/// Where an argument's bytes start: the second page, which is zeros, and
/// so valid UTF-8 however long the argument.
const ZEROS: usize = 65_536;

/// `resolve` growing its memory to three pages, then running `call`.
fn calling(guest: Guest, call: &str) -> Guest {
    let body = format!("(drop (memory.grow (i32.const 2)))\n {call}\n i32.const {RESULT}");
    guest.body(RESOLVE, &body)
}

async fn resolved(harness: &Harness, guest: Guest, tail: &str) -> Result<(), Fault> {
    let mut instance = harness.start(&guest.build(), tail, &[]).await.expect("starts");
    instance.resolve(&request()).await.map(|_| ())
}

fn log_write(len: usize) -> Guest {
    let guest = Guest::new();
    let write = guest.import("bitwire:plugin/log", "write");
    let call = format!("(call {write} (i32.const 2) (i32.const {ZEROS}) (i32.const {len}))");
    calling(guest, &call)
}

/// `credentials.set` of a one-byte key and a value of `len` bytes, an
/// import this host does not provide.
fn credentials_set(len: usize) -> Guest {
    let guest = Guest::new();
    let set = guest.import("bitwire:plugin/credentials", "set");
    let call = format!(
        "(call {set} (i32.const {ZEROS}) (i32.const 1) (i32.const {ZEROS}) (i32.const {len}) (i32.const {SCRATCH}))"
    );
    calling(guest, &call)
}

fn is_lifting_refused(fault: &Fault) -> bool {
    fault.kind == FaultKind::Trap && fault.message.contains(&Trap::HostcallFuelExhausted.to_string())
}

#[tokio::test]
async fn an_argument_past_the_bound_traps_before_the_host_copies_it() {
    let harness = Harness::new();
    let tail = "[capabilities]\ncredentials = { keys = [\"k\"], purpose = \"Sign in\" }";

    let logged = resolved(&harness, log_write(MAX_IMPORT_ARGUMENT_BYTES), "").await;
    let long_log = resolved(&harness, log_write(MAX_IMPORT_ARGUMENT_BYTES + 1), "").await;
    let long_secret = resolved(&harness, credentials_set(MAX_IMPORT_ARGUMENT_BYTES), tail).await;

    assert_eq!(logged, Ok(()), "the bound itself is lifted");
    let long_log = long_log.expect_err("one byte more traps");
    assert!(is_lifting_refused(&long_log), "{long_log}");
    let long_secret = long_secret.expect_err("an unprovided import lifts no more");
    assert!(is_lifting_refused(&long_secret), "{long_secret}");
}

/// 100 keys of 256 bytes, so each listing hands the guest 25,600 bytes.
async fn fill(harness: &Harness) {
    for index in 0..100 {
        let entry = KvEntry {
            key: KvKey {
                plugin: id(),
                key: format!("{index:03}{}", "k".repeat(253)),
            },
            value: Vec::new(),
            expires_at: None,
        };
        let write = KvWrite::new(entry, 1 << 20, NOW).expect("within the limits");
        harness.state.kv_set(write).await.expect("stored");
    }
}

#[tokio::test]
async fn listing_keys_is_charged_by_the_byte() {
    // 20 listings cost 20,000 fuel as calls and 512,000 more by the byte,
    // past the 300,000 the call has.
    let harness = Harness::with_config(HostConfig {
        fuel_per_call: 300_000,
        yield_interval: 300_000,
    });
    let guest = Guest::new();
    let list = guest.import("bitwire:plugin/kv", "list-keys");
    let body = format!(
        "(local $calls i32)\n(drop (memory.grow (i32.const 15)))\n\
         (loop (call {list} (i32.const {DATA}) (i32.const 0) (i32.const {SCRATCH}))\n \
         (local.set $calls (i32.add (local.get $calls) (i32.const 1)))\n (br_if 0 (i32.lt_u (local.get $calls) (i32.const 20))))\n \
         i32.const {RESULT}"
    );
    let guest = guest.body(RESOLVE, &body).build();
    let mut instance = harness
        .start(&guest, "[capabilities]\nstorage = {}", &[Capability::Storage])
        .await
        .expect("starts");
    fill(&harness).await;

    let fault = instance.resolve(&request()).await.expect_err("out of fuel");

    assert_eq!(fault.kind, FaultKind::OutOfFuel, "{fault}");
}

/// A component whose own core module, as it starts, makes `count` handles
/// of a resource the component defines.
fn making_handles(count: usize) -> Vec<u8> {
    let base = Guest::new().build();
    let items = format!(
        "(type $bw_res (resource (rep i32)))\n\
         (core func $bw_new (canon resource.new $bw_res))\n\
         (core module $bw_fill\n\
           (import \"\" \"new\" (func $new (param i32) (result i32)))\n\
           (func $go (local i32)\n\
             (loop (drop (call $new (local.get 0)))\n\
               (local.set 0 (i32.add (local.get 0) (i32.const 1)))\n\
               (br_if 0 (i32.lt_u (local.get 0) (i32.const {count})))))\n\
           (start $go))\n\
         (core instance $bw_imports (export \"new\" (func $bw_new)))\n\
         (core instance (instantiate $bw_fill (with \"\" (instance $bw_imports))))"
    );
    with_items(&base, &items)
}

#[tokio::test]
async fn a_component_holds_a_bounded_number_of_handles() {
    let harness = Harness::new();

    let within = harness.start(&making_handles(MAX_RESOURCES), "", &[]).await;
    let past = harness.start(&making_handles(MAX_RESOURCES + 1), "", &[]).await;

    assert!(within.is_ok(), "{:?}", within.err());
    let fault = past.err().expect("one handle more is refused");
    assert_eq!(fault.kind, FaultKind::Instantiate, "{}", fault.message);
}
