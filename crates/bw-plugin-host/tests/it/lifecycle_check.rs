//! The check an install makes before it stores anything (PLUGINS §8.1):
//! instantiating runs the component's core start functions, which may call
//! imports, so it runs them with nothing granted and into a log and
//! counters of its own, and leaves no trace on the plugin it checks.

use std::sync::Arc;

use crate::support::guest::{DATA, Guest, RESULT, byte, word};
use crate::support::host::id;
use crate::support::lifecycle::Plugins;
use crate::support::watched_state::{Hold, WatchedState};
use crate::support::{component_with_mistyped_resolve, with_items};
use bw_core::ports::{PluginRefusalKind, PluginStatePort, PluginsPort};
use bw_testkit::fakes::MemoryState;

/// A manifest tail requiring `storage`, which installing grants.
const STORAGE: &str = "[capabilities]\nstorage = {}";

/// A core module whose start function writes a log line and sets the key
/// `k`, instantiated once the component's own memory exists, through
/// imports lowered as the component's are but allocating from a module of
/// its own, since the component's `realloc` traps.
const STARTING: &str = r#"
(core module $allocating
  (import "host" "memory" (memory 0))
  (global $next (mut i32) (i32.const 1024))
  (func (export "realloc") (param i32 i32 i32 i32) (result i32)
    (global.get $next)
    (global.set $next (i32.add (global.get $next) (local.get 3)))))
(core instance $allocating-host (export "memory" (memory $memory)))
(core instance $allocator (instantiate $allocating (with "host" (instance $allocating-host))))
(alias core export $allocator "realloc" (core func $starting-realloc))
(core module $starting
  (import "host" "memory" (memory 0))
  (import "host" "set" (func $set (param i32 i32 i32 i32 i32 i32 i32)))
  (import "host" "write" (func $write (param i32 i32 i32)))
  (func $start
    (drop (memory.grow (i32.const 1)))
    (i32.store8 (i32.const 0) (i32.const 107))
    (call $set (i32.const 0) (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 0) (i32.const 0) (i32.const 16))
    (call $write (i32.const 0) (i32.const 0) (i32.const 1)))
  (start $start))
(core func $starting-set (canon lower (func $set) (memory $memory) (realloc $starting-realloc) string-encoding=utf8))
(core func $starting-write (canon lower (func $write) (memory $memory) string-encoding=utf8))
(core instance $starting-host
  (export "memory" (memory $memory))
  (export "set" (func $starting-set))
  (export "write" (func $starting-write)))
(core instance (instantiate $starting (with "host" (instance $starting-host))))
"#;

/// A lifecycle over a store that can hide a plugin from one lookup.
fn watched() -> (Plugins, Arc<WatchedState>) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(WatchedState::new(state.clone(), Hold::Nothing));
    (Plugins::reading(port.clone(), state), port)
}

/// The store keeps key-value rows only for a stored plugin, so the check
/// is of a second install of a plugin already installed, which looked
/// for the id before the first was stored: the store hides the first
/// from that lookup.
#[tokio::test]
async fn the_check_runs_start_functions_with_nothing_granted_and_leaves_nothing() {
    let (plugins, port) = watched();
    plugins
        .install(&Guest::new().build(), STORAGE)
        .await
        .expect("installed");
    port.hide_once(id());
    let component = with_items(&component_with_mistyped_resolve(), STARTING);

    let refusal = plugins.install(&component, STORAGE).await.expect_err("refused");

    assert_eq!(
        refusal.kind,
        PluginRefusalKind::InvalidPackage,
        "{}",
        refusal.message
    );
    assert_eq!(plugins.state.kv_bytes(&id()).await.expect("store"), 0);
    let lines = plugins.logs.lines(&id());
    assert!(lines.is_empty(), "{lines:?}");
}

/// As above, the second install looked for the id before the first was
/// stored, so it checks its package while the first runs.
#[tokio::test]
async fn a_second_install_of_one_id_keeps_the_first_ones_log_and_faults() {
    let (plugins, port) = watched();
    let refuse = format!(
        "{}{}{} i32.const {RESULT}",
        byte(RESULT, 1),
        word(RESULT + 4, DATA),
        word(RESULT + 8, 2)
    );
    let refusing = Guest::new()
        .data(DATA, "no")
        .body("lifecycle@1.0.0-rc.1|init", &refuse)
        .build();
    plugins.install(&refusing, "").await.expect("installed");
    let before = plugins.lifecycle.logs(&id()).await.expect("logs");
    port.hide_once(id());

    let refusal = plugins.install(&refusing, "").await.expect_err("refused");

    assert_eq!(
        refusal.kind,
        PluginRefusalKind::AlreadyInstalled,
        "{}",
        refusal.message
    );
    let after = plugins.lifecycle.logs(&id()).await.expect("logs");
    assert_eq!(after.entries, before.entries);
    assert_eq!((before.faults, after.faults), (1, 1));
}
