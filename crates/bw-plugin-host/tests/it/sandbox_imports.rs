//! What a plugin's import calls cost the host (PLUGINS §5): the bytes one
//! call may lift out of the guest, the bytes its host work handles, and
//! the handles the component model holds for it, each bounded.

use crate::support::guest::{DATA, Guest, RESULT, SCRATCH};
use crate::support::host::{Harness, NOW, id, request};
use crate::support::timing::backstop;
use crate::support::with_items;
use bw_core::plugin::Capability;
use bw_core::ports::{KvEntry, KvKey, KvWrite, PluginStatePort};
use bw_plugin_host::host::{Fault, FaultKind, MAX_IMPORT_ARGUMENT_BYTES, MAX_RESOURCES, ResolverInstance};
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

/// Stores an empty value under each of `names`.
async fn fill(harness: &Harness, names: impl IntoIterator<Item = String>) {
    for name in names {
        let entry = KvEntry {
            key: KvKey {
                plugin: id(),
                key: name,
            },
            value: Vec::new(),
            expires_at: None,
        };
        let write = KvWrite::new(entry, 1 << 20, NOW).expect("within the limits");
        harness.state.kv_set(write).await.expect("stored");
    }
}

/// `list-keys` of the empty prefix after the key at `after` (`None`
/// when `after` is 0), `limit` keys at most, its answer at `SCRATCH`.
fn list_keys(list: u32, after: u32, limit: u32) -> String {
    let is_after = u32::from(after != 0);
    format!(
        "(call {list} (i32.const {DATA}) (i32.const 0) (i32.const {is_after}) (i32.const {after}) \
         (i32.const {is_after}) (i32.const {limit}) (i32.const {SCRATCH}))"
    )
}

async fn started_with_storage(harness: &Harness, guest: Vec<u8>) -> ResolverInstance {
    let started = harness.start(&guest, "[capabilities]\nstorage = {}", &[Capability::Storage]);
    started.await.expect("starts")
}

#[tokio::test]
async fn listing_keys_is_charged_for_each_key_at_its_row() {
    // 95 one-byte keys: 40 listings cost 40,000 fuel as calls and 247,000
    // more at 65 a key, past the 200,000 the call has; by their bytes
    // alone they would cost 3,800.
    let harness = Harness::with_config(backstop(200_000));
    let guest = Guest::new();
    let list = list_keys(guest.import("bitwire:plugin/kv", "list-keys"), 0, 1_000);
    let body = format!(
        "(local $calls i32)\n(drop (memory.grow (i32.const 15)))\n\
         (loop {list}\n \
         (local.set $calls (i32.add (local.get $calls) (i32.const 1)))\n (br_if 0 (i32.lt_u (local.get $calls) (i32.const 40))))\n \
         i32.const {RESULT}"
    );
    let mut instance = started_with_storage(&harness, guest.body(RESOLVE, &body).build()).await;
    fill(&harness, (0x20_u8..0x7f).map(|byte| char::from(byte).to_string())).await;

    let fault = instance.resolve(&request()).await.expect_err("out of fuel");

    assert_eq!(fault.kind, FaultKind::OutOfFuel, "{fault}");
}

#[tokio::test]
async fn a_listing_pages_after_its_key_and_refuses_a_limit_of_none() {
    // The guest traps unless the page after "b" of 2 keys starts at "c",
    // and a listing of no keys is refused.
    let harness = Harness::new();
    let guest = Guest::new().data(DATA, "b");
    let list = guest.import("bitwire:plugin/kv", "list-keys");
    let (paged, refused) = (list_keys(list, DATA, 2), list_keys(list, 0, 0));
    let (ptr, len) = (SCRATCH + 4, SCRATCH + 8);
    let body = format!(
        "{paged}\n (if (i32.load8_u (i32.const {SCRATCH})) (then unreachable))\n \
         (if (i32.ne (i32.load (i32.const {len})) (i32.const 2)) (then unreachable))\n \
         (if (i32.ne (i32.load8_u (i32.load (i32.load (i32.const {ptr})))) (i32.const 99)) (then unreachable))\n \
         {refused}\n (if (i32.eqz (i32.load8_u (i32.const {SCRATCH}))) (then unreachable))\n i32.const {RESULT}"
    );
    let mut instance = started_with_storage(&harness, guest.body(RESOLVE, &body).build()).await;
    fill(&harness, ["a", "b", "c", "d", "e"].map(str::to_owned)).await;

    let answer = instance.resolve(&request()).await;

    assert!(answer.is_ok(), "{:?}", answer.err());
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
