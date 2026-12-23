//! The fixture plugin, built by a real toolchain, through the lifecycle:
//! installed and started with `init`, stopped with `shutdown` at exit, and
//! removed with its `on-uninstall` run, at debug and at release.

use crate::support::fixture::{Profile, component};
use crate::support::host::id;
use crate::support::lifecycle::Plugins;
use bw_core::plugin::PluginChange;
use bw_core::ports::{PluginStatePort, PluginsPort};

fn said(plugins: &Plugins) -> Vec<String> {
    plugins
        .logs
        .lines(&id())
        .into_iter()
        .map(|line| line.message)
        .collect()
}

#[tokio::test]
async fn the_fixture_installs_starts_and_stops_at_exit() {
    for profile in Profile::ALL {
        let plugins = Plugins::new();

        let (_, change) = plugins.install(&component(profile), "").await.expect("installed");
        plugins.lifecycle.shutdown().await;

        assert_eq!(change, PluginChange::Installed, "{profile:?}");
        assert_eq!(said(&plugins), ["fixture starts", "fixture stops"], "{profile:?}");
    }
}

#[tokio::test]
async fn the_fixture_is_removed_after_its_on_uninstall() {
    for profile in Profile::ALL {
        let plugins = Plugins::new();
        plugins.install(&component(profile), "").await.expect("installed");

        plugins.lifecycle.uninstall(&id()).await.expect("removed");

        assert_eq!(
            plugins.state.plugin(&id()).await.expect("store"),
            None,
            "{profile:?}"
        );
    }
}
