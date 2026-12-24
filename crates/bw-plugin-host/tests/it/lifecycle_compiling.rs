//! Compiling a stored plugin (PLUGINS §8.1): one package compiles at a
//! time, and never while the change lock is held, so a start waiting for
//! its compile holds up no other change. The store holds the reading of
//! one plugin's package; each check then polls another call once, which
//! on the test's single thread runs it as far as it goes without waiting,
//! so a broken rule fails the check instead of leaving the test waiting.

use std::future::Future;
use std::sync::Arc;
use std::task::Poll;

use crate::support::guest::Guest;
use crate::support::host::id;
use crate::support::lifecycle::Plugins;
use crate::support::timing::poll_once;
use crate::support::watched_state::{Hold, WatchedState};
use bw_core::plugin::{Capability, PluginChange, PluginId};
use bw_core::ports::{Grant, PluginRefusalKind, PluginsPort};
use bw_testkit::fakes::MemoryState;

const HELD: &str = "dev.example.held";
const OTHER: &str = "dev.example.other";

fn plugin(id: &str) -> PluginId {
    id.parse().expect("plugin id")
}

/// Both plugins stored on, neither running, the first one's package held.
async fn stored() -> (Plugins, Arc<WatchedState>) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(WatchedState::new(state.clone(), Hold::Package(plugin(HELD))));
    let plugins = Plugins::reading(port.clone(), state);
    for id in [HELD, OTHER] {
        plugins.stored(id, &Guest::new().build()).await;
    }
    (plugins, port)
}

/// Starts `start`, held as it reads its package, then checks that turning
/// the other plugin off goes through at once.
async fn holds_no_change<F: Future>(plugins: &Plugins, held: &WatchedState, start: F) {
    let mut start = std::pin::pin!(start);
    assert!(poll_once(&mut start).await.is_pending(), "held at its package");
    let other = plugin(OTHER);
    let mut disable = std::pin::pin!(plugins.lifecycle.disable(&other));

    let disabled = poll_once(&mut disable).await;

    held.open();
    assert!(
        matches!(disabled, Poll::Ready(Ok(()))),
        "the change waited for a compile"
    );
    drop(start.await);
}

#[tokio::test]
async fn enabling_holds_no_other_change_while_it_compiles() {
    let (plugins, held) = stored().await;
    let id = plugin(HELD);
    let enable = plugins.lifecycle.enable(&id);

    holds_no_change(&plugins, &held, enable).await;
}

#[tokio::test]
async fn resuming_holds_no_other_change_while_it_compiles() {
    let (plugins, held) = stored().await;
    let resume = plugins.lifecycle.resume();

    holds_no_change(&plugins, &held, resume).await;
}

#[tokio::test]
async fn a_second_start_waits_for_the_first_to_compile_before_it_reads() {
    let (plugins, held) = stored().await;
    let (first_id, second_id) = (plugin(HELD), plugin(OTHER));
    let mut first = std::pin::pin!(plugins.lifecycle.enable(&first_id));
    assert!(poll_once(&mut first).await.is_pending(), "held at its package");
    let mut second = std::pin::pin!(plugins.lifecycle.enable(&second_id));

    let waited = poll_once(&mut second).await.is_pending();
    let reads = held.reads(&second_id);

    held.open();
    assert!(waited, "the second start went ahead");
    assert_eq!(reads, 0, "the second package was read while the first compiled");
    assert_eq!(first.await.expect("first started"), PluginChange::Enabled);
    assert_eq!(second.await.expect("second started"), PluginChange::Enabled);
}

#[tokio::test]
async fn a_grant_that_is_refused_compiles_nothing() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(WatchedState::new(state.clone(), Hold::Nothing));
    let plugins = Plugins::reading(port.clone(), state);
    plugins
        .install(&Guest::new().build(), "")
        .await
        .expect("installed");
    let grant = Grant {
        capability: Capability::Exec,
        is_granted: true,
    };
    let reads = port.reads(&id());

    let refusal = plugins
        .lifecycle
        .set_grant(&id(), grant)
        .await
        .expect_err("not requested");

    assert_eq!(refusal.kind, PluginRefusalKind::NotRequested);
    assert_eq!(port.reads(&id()), reads, "the package was read to compile it");
}
