//! The WASI a plugin sees (PLUGINS §5 "WASI base"), through the real WASI
//! imports: sockets and name lookups refused, `wasi:http` not linked,
//! `exit` a fault, and stdout bounded on its way to the plugin log.

use crate::support::guest::{DATA, Guest, RESULT, SCRATCH, byte};
use crate::support::host::{Harness, request};
use crate::support::with_items;
use bw_plugin_host::host::bindings::bitwire::plugin::types::PluginError;
use bw_plugin_host::host::{FaultKind, LoadError, OUTPUT_BYTES};
use bw_plugin_host::logs::MAX_LINE_BYTES;

const RESOLVE: &str = "resolver@1.0.0-rc.1|resolve";

/// Runs `call`, which leaves a WASI `result` at `SCRATCH`, and answers
/// `retry-after(1)` when it was an error, or an empty resolution.
fn erred(call: &str) -> String {
    format!(
        "{call}\n i32.const {SCRATCH}\n i32.load8_u\n (if (then {}{}))\n i32.const {RESULT}",
        byte(RESULT, 1),
        byte(RESULT + 4, 2)
    )
}

async fn is_refused(guest: Guest) -> bool {
    let harness = Harness::new();
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");
    match instance.resolve(&request()).await.expect("no fault") {
        Err(PluginError::RetryAfter(_)) => true,
        Ok(_) => false,
        Err(other) => panic!("unexpected answer {other:?}"),
    }
}

#[tokio::test]
async fn a_socket_cannot_be_made() {
    let guest = Guest::new();
    let create = guest.import("wasi:sockets/tcp-create-socket", "create-tcp-socket");
    let body = erred(&format!("(call {create} (i32.const 0) (i32.const {SCRATCH}))"));

    assert!(is_refused(guest.body(RESOLVE, &body)).await);
}

#[tokio::test]
async fn a_name_cannot_be_looked_up() {
    let guest = Guest::new().data(DATA, "example.com");
    let network = guest.import("wasi:sockets/instance-network", "instance-network");
    let lookup = guest.import("wasi:sockets/ip-name-lookup", "resolve-addresses");
    let call =
        format!("(call {lookup} (call {network}) (i32.const {DATA}) (i32.const 11) (i32.const {SCRATCH}))");

    assert!(is_refused(guest.body(RESOLVE, &erred(&call))).await);
}

#[test]
fn a_component_importing_wasi_http_does_not_link() {
    let harness = Harness::new();
    let base = Guest::new().build();
    let component = with_items(
        &base,
        "(import \"wasi:http/outgoing-handler@0.2.12\" (instance (export \"handle\" (func))))",
    );
    let archive = crate::support::bwx(&[
        (
            "bitwire-plugin.toml",
            crate::support::RESOLVER_MANIFEST.as_bytes(),
        ),
        ("plugin.wasm", &component),
    ]);
    let package = crate::support::read(&archive).expect("reads");

    let refused = harness.host.compile(&package).err().expect("refused");

    assert!(matches!(refused, LoadError::Link(_)), "{refused}");
}

#[tokio::test]
async fn exit_is_a_fault_that_discards_the_instance() {
    let harness = Harness::new();
    let guest = Guest::new();
    let exit = guest.import("wasi:cli/exit", "exit");
    let body = format!("(call {exit} (i32.const 0))\n i32.const {RESULT}");
    let mut instance = harness
        .start(&guest.body(RESOLVE, &body).build(), "", &[])
        .await
        .expect("starts");

    let fault = instance.resolve(&request()).await.expect_err("exit traps");

    assert_eq!(fault.kind, FaultKind::Trap);
    assert!(instance.is_discarded());
}

#[tokio::test]
async fn stdout_reaches_the_log_through_wasi_streams_bounded() {
    // Eight writes of one 4 KiB line each: the log keeps what fits in the
    // 16 KiB kept between drains, four lines, each cut to the line limit.
    let harness = Harness::new();
    let line = format!("{}\\0a", "a".repeat(4095));
    let guest = Guest::new().data(DATA, &line);
    let stdout = guest.import("wasi:cli/stdout", "get-stdout");
    let write = guest.import(
        "wasi:io/streams",
        "[method]output-stream.blocking-write-and-flush",
    );
    let body = format!(
        "(local i32 i32)\n(local.set 2 (call {stdout}))\n\
         (loop (call {write} (local.get 2) (i32.const {DATA}) (i32.const 4096) (i32.const 7000))\n \
         (local.set 1 (i32.add (local.get 1) (i32.const 1)))\n (br_if 0 (i32.lt_u (local.get 1) (i32.const 8))))\n \
         i32.const {RESULT}"
    );
    let mut instance = harness
        .start(&guest.body(RESOLVE, &body).build(), "", &[])
        .await
        .expect("starts");

    instance
        .resolve(&request())
        .await
        .expect("no fault")
        .expect("resolved");

    let lines = harness.log();
    assert_eq!(lines.len(), OUTPUT_BYTES / 4096);
    assert!(lines.iter().all(|line| line.message.len() == MAX_LINE_BYTES));
}

#[tokio::test]
async fn a_logged_line_loses_its_bidirectional_and_zero_width_characters() {
    let harness = Harness::new();
    let message = "\\e2\\80\\aeexe.gnp\\e2\\80\\8b ok\\0a[error] forged";
    let guest = Guest::new().data(DATA, message);
    let write = guest.import("bitwire:plugin/log", "write");
    let body = format!("(call {write} (i32.const 2) (i32.const {DATA}) (i32.const 31))\n i32.const {RESULT}");
    let mut instance = harness
        .start(&guest.body(RESOLVE, &body).build(), "", &[])
        .await
        .expect("starts");

    instance
        .resolve(&request())
        .await
        .expect("no fault")
        .expect("resolved");

    let lines = harness.log();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].message, "exe.gnp ok[error] forged");
}
