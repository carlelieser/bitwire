//! The capability broker on every import (PLUGINS §4): anything not
//! granted is denied, a granted capability this host lacks is
//! unsupported, and nothing ambient reaches a plugin. Each fixture calls
//! one import and answers `retry-after(n)`, `n` being the `host-error`
//! case it got back, or an empty resolution when the call succeeded.

use crate::support;

use crate::support::guest::{DATA, Guest, RESULT, SCRATCH, byte};
use crate::support::host::{Harness, NOW, id, request};
use bw_core::plugin::Capability;
use bw_core::ports::{KvKey, PluginStatePort};
use bw_plugin_host::broker::{Denial, DenialKind};
use bw_plugin_host::host::bindings::bitwire::plugin::types::PluginError;
use bw_plugin_host::host::{Fault, FaultKind, LoadError, ResolverInstance};

/// `host-error` cases, as the guest sees them.
const DENIED: u32 = 0;
const UNSUPPORTED: u32 = 1;
const QUOTA_EXCEEDED: u32 = 2;

/// A manifest tail asking for `storage`.
const STORAGE: &str = "[capabilities]\nstorage = {}";

/// Where a fixture keeps its key, past the 64 bytes of value at `DATA`.
const KEY: u32 = 2200;

/// Runs `call`, which leaves a `result<_, host-error>` at `SCRATCH`, and
/// answers with what it found.
fn reporting(call: &str) -> String {
    format!(
        "{call}\n i32.const {SCRATCH}\n i32.load8_u\n (if (then {}{} i32.const {} i32.const {SCRATCH} i32.load8_u offset=4 i32.store))\n i32.const {RESULT}",
        byte(RESULT, 1),
        byte(RESULT + 4, 2),
        RESULT + 8
    )
}

/// `kv.set("k", <len bytes from DATA>)`.
fn kv_set(guest: &Guest, len: u32) -> String {
    let set = guest.import("bitwire:plugin/kv", "set");
    format!(
        "i32.const {KEY} i32.const 1 i32.const {DATA} i32.const {len} i32.const 0 i32.const 0 i32.const {SCRATCH} call {set}"
    )
}

/// What the `started` instance's `resolve` answered.
async fn answer(started: Result<ResolverInstance, Fault>) -> Result<(), u32> {
    let mut instance = started.expect("starts");
    match instance.resolve(&request()).await.expect("no fault") {
        Ok(_) => Ok(()),
        Err(PluginError::RetryAfter(case)) => Err(case),
        Err(other) => panic!("unexpected answer {other:?}"),
    }
}

fn kv_guest(len: u32) -> Guest {
    let guest = Guest::new().data(KEY, "k").data(DATA, &"v".repeat(64));
    let body = reporting(&kv_set(&guest, len));
    guest.body("resolver@1.0.0-rc.1|resolve", &body)
}

async fn stored(harness: &Harness) -> Option<Vec<u8>> {
    let key = KvKey {
        plugin: id(),
        key: "k".to_owned(),
    };
    harness.state.kv_get(&key, NOW).await.expect("read")
}

#[tokio::test]
async fn kv_works_with_storage_granted() {
    let harness = Harness::new();

    let guest = kv_guest(3).build();
    let answer = answer(harness.start(&guest, STORAGE, &[Capability::Storage]).await).await;

    assert_eq!(answer, Ok(()));
    assert_eq!(stored(&harness).await, Some(b"vvv".to_vec()));
}

#[tokio::test]
async fn kv_is_denied_when_requested_but_not_granted() {
    let harness = Harness::new();

    let answer = answer(harness.start(&kv_guest(3).build(), STORAGE, &[]).await).await;

    assert_eq!(answer, Err(DENIED));
    assert_eq!(stored(&harness).await, None, "a denied call stores nothing");
}

#[tokio::test]
async fn a_grant_the_manifest_does_not_request_is_ignored() {
    let harness = Harness::new();

    let answer = answer(
        harness
            .start(&kv_guest(3).build(), "", &[Capability::Storage])
            .await,
    )
    .await;

    assert_eq!(answer, Err(DENIED));
}

#[tokio::test]
async fn kv_refuses_writes_past_the_quota() {
    let harness = Harness::new();
    let tail = "[capabilities]\nstorage = { quota = \"32B\" }";

    let answer = answer(
        harness
            .start(&kv_guest(64).build(), tail, &[Capability::Storage])
            .await,
    )
    .await;

    assert_eq!(answer, Err(QUOTA_EXCEEDED));
    assert_eq!(stored(&harness).await, None);
}

fn credentials_guest() -> Guest {
    let guest = Guest::new().data(KEY, "k");
    let get = guest.import("bitwire:plugin/credentials", "get");
    let body = reporting(&format!(
        "i32.const {KEY} i32.const 1 i32.const {SCRATCH} call {get}"
    ));
    guest.body("resolver@1.0.0-rc.1|resolve", &body)
}

#[tokio::test]
async fn a_granted_capability_this_host_lacks_is_unsupported() {
    let harness = Harness::new();
    let tail = "[capabilities]\ncredentials = { keys = [\"token\"], purpose = \"Sign in\" }";

    let guest = credentials_guest().build();
    let granted = answer(harness.start(&guest, tail, &[Capability::Credentials]).await).await;
    let ungranted = answer(harness.start(&guest, tail, &[]).await).await;

    assert_eq!(granted, Err(UNSUPPORTED));
    assert_eq!(ungranted, Err(DENIED));
}

fn net_guest() -> Guest {
    let guest = Guest::new();
    let online = guest.import("bitwire:plugin/net", "is-online");
    guest.body(
        "resolver@1.0.0-rc.1|resolve",
        &format!("call {online}\n drop\n i32.const {RESULT}"),
    )
}

/// The denial `net` ended the call with, the plugin asking for `network`
/// and the user granting `grants`.
async fn net_denial(grants: &[Capability]) -> Option<Denial> {
    let harness = Harness::new();
    let tail = "[capabilities]\nnetwork = { hosts = [\"example.com\"] }";
    let mut instance = harness
        .start(&net_guest().build(), tail, grants)
        .await
        .expect("starts");
    let fault = instance.resolve(&request()).await.expect_err("refused");
    match fault.kind {
        FaultKind::CapabilityDenied(denial) => Some(denial),
        _ => None,
    }
}

#[tokio::test]
async fn net_is_unsupported_while_network_is_not_provided_granted_or_not() {
    let unsupported = Some(Denial {
        kind: DenialKind::Unsupported,
        capability: Capability::Network,
    });

    assert_eq!(net_denial(&[Capability::Network]).await, unsupported);
    assert_eq!(net_denial(&[]).await, unsupported);
}

#[tokio::test]
async fn nothing_ambient_reaches_the_plugin() {
    let harness = Harness::new();
    let guest = Guest::new();
    let lists = [
        guest.import("wasi:cli/environment", "get-environment"),
        guest.import("wasi:cli/environment", "get-arguments"),
        guest.import("wasi:filesystem/preopens", "get-directories"),
    ];
    // Each call writes a list at SCRATCH; their lengths are summed and a
    // non-empty one answers `not-applicable`.
    let mut body = String::from("i32.const 0\n");
    for function in lists {
        body.push_str(&format!(
            "i32.const {SCRATCH} call {function} i32.const {SCRATCH} i32.load offset=4 i32.add\n"
        ));
    }
    body.push_str(&format!("(if (then {})) i32.const {RESULT}", byte(RESULT, 1)));
    let guest = guest.body("resolver@1.0.0-rc.1|resolve", &body);
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");

    let answer = instance.resolve(&request()).await.expect("no fault");

    assert!(
        answer.is_ok(),
        "no environment, arguments, or preopened directories"
    );
}

#[tokio::test]
async fn a_component_importing_outside_the_wit_is_refused_when_compiled() {
    let harness = Harness::new();
    let component = support::component_with_extra_import();
    let archive = support::bwx(&[
        ("bitwire-plugin.toml", support::RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &component),
    ]);
    let package = support::read(&archive).expect("reads");

    let refused = harness.host.compile(&package).err().expect("refused");

    assert!(matches!(refused, LoadError::Link(_)), "{refused}");
}

/// Wasmtime checks an exported interface's functions by name when the
/// component links and by type when it is instantiated, before any of its
/// functions is called.
#[tokio::test]
async fn an_export_of_the_right_name_and_the_wrong_type_does_not_start() {
    let harness = Harness::new();
    let component = support::component_with_mistyped_resolve();

    let refused = harness.start(&component, "", &[]).await.err().expect("refused");

    assert_eq!(refused.kind, FaultKind::Instantiate, "{}", refused.message);
}

#[test]
fn the_broker_denies_ungranted_and_refuses_unprovided_capabilities() {
    let manifest = bw_plugin_host::manifest::Manifest::parse(&format!(
        "{}\n[capabilities]\nstorage = {{}}\nnotify = {{}}",
        support::RESOLVER_MANIFEST
    ))
    .expect("manifest parses");
    let broker = bw_plugin_host::broker::Broker::new(
        &manifest,
        &bw_plugin_host::broker::Grants::new(&[Capability::Storage, Capability::Notify]),
    );
    let refused = |capability| broker.check(capability).map_err(|denial| denial.kind);

    assert_eq!(refused(Capability::Storage), Ok(()));
    assert_eq!(
        refused(Capability::Notify),
        Err(bw_plugin_host::broker::DenialKind::Unsupported)
    );
    assert_eq!(
        refused(Capability::Network),
        Err(bw_plugin_host::broker::DenialKind::Denied)
    );
}
