//! The engine's plugin lifecycle around its start and exit.

use std::sync::Arc;

use bw_plugin_host::lifecycle::Lifecycle;
use tokio::task::JoinHandle;

/// The engine's plugins, resumed in the background once it serves, so a
/// slow or failing plugin never delays or fails the engine's start.
pub(crate) struct Plugins {
    lifecycle: Arc<Lifecycle>,
    resuming: JoinHandle<()>,
}

impl Plugins {
    pub(crate) fn resume(lifecycle: Arc<Lifecycle>) -> Self {
        let resumed = Arc::clone(&lifecycle);
        // A store that cannot list plugins leaves them all off, which
        // `plugin.list` shows; nothing else is to be done with it here.
        let resuming = tokio::spawn(async move { drop(resumed.resume().await) });
        Self { lifecycle, resuming }
    }

    pub(crate) async fn stop(self) {
        self.resuming.abort();
        drop(self.resuming.await);
        self.lifecycle.shutdown().await;
    }
}
