//! Every setting that holds a person's text, set to text that holds the
//! sentinel: a folder in the home, a proxy's host and sign-in name, lists
//! of hosts and extensions, and a category of the person's.

use bw_app::Engine;
use bw_core::api::settings::SettingsPatch;
use serde_json::json;

use super::stage::{SENTINEL, Scene};

/// The keys the patch changes.
pub const CHANGED: [&str; 8] = [
    "connections.per_job",
    "storage.default_dir",
    "categories.user",
    "clipboard.extensions",
    "tls.insecure_hosts",
    "proxy.manual.host",
    "proxy.manual.user",
    "proxy.bypass",
];

pub async fn set_to_the_sentinel(engine: &Engine, scene: &Scene) {
    let folder = scene.chosen.display().to_string();
    let host = format!("{SENTINEL}.example");
    let patch = json!({
        "connections.per_job": 4,
        "storage.default_dir": folder,
        "categories.user": [{
            "id": SENTINEL,
            "name": format!("{SENTINEL}-category"),
            "extensions": [SENTINEL],
            "folder": folder,
        }],
        "clipboard.extensions": [SENTINEL],
        "tls.insecure_hosts": [host],
        "proxy.manual.host": host,
        "proxy.manual.user": format!("{SENTINEL}-proxy-user"),
        "proxy.bypass": [host],
    });
    let patch: SettingsPatch = serde_json::from_value(patch).expect("a patch");
    engine.patch_settings(&patch).await.expect("the settings take it");
}
