//! Inspecting and installing sideloaded packages (PLUGINS §8, §9.2).

use crate::support;

use crate::support::guest::{DATA, Guest, RESULT, byte, word};
use crate::support::host::id;
use crate::support::lifecycle::Plugins;
use crate::support::{RESOLVER_MANIFEST, component_with_extra_import};
use bw_core::api::plugin::{CapabilityName, CapabilityState, ExtensionKindName, PluginStatus, Verification};
use bw_core::plugin::{Capability, PluginChange};
use bw_core::ports::{PluginInstall, PluginRefusalKind, PluginStatePort, PluginsPort};

const STORAGE_AND_NETWORK: &str =
    "[capabilities]\nstorage = {}\nnetwork = { hosts = [\"example.com\"], optional = true }";

#[tokio::test]
async fn inspecting_reads_the_package_and_installs_nothing() {
    let plugins = Plugins::new();
    let path = plugins.write(
        &format!("{RESOLVER_MANIFEST}\n{STORAGE_AND_NETWORK}"),
        &Guest::new().build(),
    );

    let inspected = plugins.lifecycle.inspect(path).await.expect("inspected");

    let view = &inspected.plugin;
    assert_eq!(
        (view.id.as_str(), view.name.as_str()),
        ("dev.example.releases", "Releases")
    );
    assert_eq!(view.status, PluginStatus::Disabled);
    assert!(view.is_sideloaded);
    let states: Vec<_> = view
        .capabilities
        .iter()
        .map(|view| (view.name, view.state, view.is_optional))
        .collect();
    assert_eq!(
        states,
        [
            (CapabilityName::Network, CapabilityState::Unavailable, true),
            (CapabilityName::Storage, CapabilityState::Revoked, false),
        ]
    );
    assert_eq!(inspected.package_hash.len(), 64);
    assert_eq!(inspected.verification, Verification::Unsigned);
    assert_eq!(inspected.extensions[0].kind, ExtensionKindName::Resolver);
    assert_eq!(inspected.extensions[0].name, "releases");
    assert!(plugins.lifecycle.list().await.expect("listed").is_empty());
}

#[tokio::test]
async fn installing_grants_what_is_required_and_starts_it() {
    let plugins = Plugins::new();

    let (installed, change) = plugins
        .install(&Guest::new().build(), STORAGE_AND_NETWORK)
        .await
        .expect("installed");

    assert_eq!((installed, change), (id(), PluginChange::Installed));
    let record = plugins.state.plugin(&id()).await.expect("store").expect("stored");
    assert_eq!(
        record.grants,
        [Capability::Storage],
        "the optional network is not granted"
    );
    let listed = plugins.lifecycle.list().await.expect("listed");
    assert_eq!(listed[0].status, PluginStatus::Enabled);
    assert_eq!(listed[0].capabilities[1].state, CapabilityState::Granted);
}

#[tokio::test]
async fn a_package_changed_since_it_was_inspected_is_refused() {
    let plugins = Plugins::new();
    let path = plugins.write(RESOLVER_MANIFEST, &Guest::new().build());
    let package_hash = plugins
        .lifecycle
        .inspect(path.clone())
        .await
        .expect("inspected")
        .package_hash;
    plugins.write(
        &format!("{RESOLVER_MANIFEST}\n[capabilities]\nstorage = {{}}"),
        &Guest::new().build(),
    );

    let install = PluginInstall {
        path,
        package_hash,
        can_sideload: true,
    };
    let refusal = plugins.lifecycle.install(install).await.expect_err("changed");

    assert_eq!(refusal.kind, PluginRefusalKind::DigestMismatch);
    assert_eq!(refusal.plugin, Some(id()));
    assert!(plugins.state.plugin(&id()).await.expect("store").is_none());
}

#[tokio::test]
async fn nothing_is_installed_from_a_file_while_sideloading_is_off() {
    let plugins = Plugins::new();
    let path = plugins.write(RESOLVER_MANIFEST, &Guest::new().build());
    let package_hash = plugins
        .lifecycle
        .inspect(path.clone())
        .await
        .expect("inspected")
        .package_hash;

    let install = PluginInstall {
        path,
        package_hash,
        can_sideload: false,
    };
    let refusal = plugins
        .lifecycle
        .install(install)
        .await
        .expect_err("sideloading off");

    assert_eq!(refusal.kind, PluginRefusalKind::SideloadingOff);
    assert!(plugins.state.plugin(&id()).await.expect("store").is_none());
}

#[tokio::test]
async fn a_component_that_does_not_link_is_refused_before_it_runs() {
    let plugins = Plugins::new();

    let refusal = plugins
        .install(&component_with_extra_import(), "")
        .await
        .expect_err("unlinkable");

    assert_eq!(refusal.kind, PluginRefusalKind::InvalidPackage);
    assert!(
        refusal.message.contains("test:evil/ambient"),
        "{}",
        refusal.message
    );
    assert!(plugins.state.plugin(&id()).await.expect("store").is_none());
}

#[tokio::test]
async fn kinds_this_engine_cannot_run_are_refused() {
    let plugins = Plugins::new();
    let resolver = &RESOLVER_MANIFEST[RESOLVER_MANIFEST.find("[[extension]]").expect("extension")..];
    let manifest = RESOLVER_MANIFEST.replace(
        resolver,
        "[[extension]]\nkind = \"notifier\"\nname = \"alerts\"\n",
    );
    let path = plugins.write(&manifest, &support::component("notifier-plugin"));

    let refusal = plugins.lifecycle.inspect(path).await.expect_err("notifier");

    assert_eq!(refusal.kind, PluginRefusalKind::InvalidPackage);
    assert_eq!(
        refusal.message,
        "this engine does not run notifier extensions yet"
    );
}

#[tokio::test]
async fn a_relative_path_or_a_folder_is_refused_as_unreadable() {
    let plugins = Plugins::new();
    let folder = plugins
        .write(RESOLVER_MANIFEST, &[])
        .parent()
        .expect("folder")
        .to_path_buf();

    let relative = plugins
        .lifecycle
        .inspect("plugin.bwx".into())
        .await
        .expect_err("relative");
    let directory = plugins.lifecycle.inspect(folder).await.expect_err("folder");

    assert_eq!(relative.kind, PluginRefusalKind::UnreadablePath);
    assert_eq!(directory.kind, PluginRefusalKind::UnreadablePath);
    assert_eq!(directory.message, "the path is not a file");
}

#[tokio::test]
async fn installing_a_plugin_twice_is_refused() {
    let plugins = Plugins::new();
    plugins
        .install(&Guest::new().build(), "")
        .await
        .expect("installed");

    // One that would be refused once instantiated: the id is refused first.
    let refusal = plugins
        .install(&crate::support::component_with_mistyped_resolve(), "")
        .await
        .expect_err("twice");

    assert_eq!(
        refusal.kind,
        PluginRefusalKind::AlreadyInstalled,
        "{}",
        refusal.message
    );
}

#[tokio::test]
async fn a_plugin_whose_init_fails_is_kept_off_as_faulted() {
    let plugins = Plugins::new();
    let refuse = format!(
        "{}{}{} i32.const {RESULT}",
        byte(RESULT, 1),
        word(RESULT + 4, DATA),
        word(RESULT + 8, 2)
    );
    let guest = Guest::new()
        .data(DATA, "no")
        .body("lifecycle@1.0.0-rc.1|init", &refuse);

    let (_, change) = plugins.install(&guest.build(), "").await.expect("stored");

    assert_eq!(change, PluginChange::Faulted);
    assert_eq!(
        plugins.lifecycle.list().await.expect("listed")[0].status,
        PluginStatus::Faulted
    );
    let log = plugins.lifecycle.logs(&id()).await.expect("logs");
    assert_eq!(
        log.entries[0].message,
        "engine: it did not start: plugin fault (InitFailed): no"
    );
}

#[tokio::test]
async fn strings_the_plugin_chose_are_bounded_and_cleaned() {
    let plugins = Plugins::new();
    let manifest = RESOLVER_MANIFEST.replace(
        "name = \"Releases\"",
        &format!(
            "name = \"Releases\"\ndescription = \"Safe\\u202Eexe.txt {}\"",
            "x".repeat(400)
        ),
    );
    let path = plugins.write(&manifest, &Guest::new().build());

    let view = plugins.lifecycle.inspect(path).await.expect("inspected").plugin;

    assert!(
        view.description.starts_with("Safeexe.txt xxx"),
        "the override is left out"
    );
    assert_eq!(view.description.chars().count(), 280);
}
