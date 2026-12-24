//! What the engine holds a plugin to however it is installed or resumed
//! (PLUGINS §4, §8; ADR-0005: a plugin fault never takes the engine down).

use std::sync::Arc;
use std::time::Duration;

use crate::support::guest::Guest;
use crate::support::host::id;
use crate::support::lifecycle::Plugins;
use crate::support::watched_state::{Hold, WatchedState};
use crate::support::timing::poll_once;
use bw_core::api::plugin::PluginStatus;
use bw_core::plugin::{Capability, PluginId};
use bw_core::ports::{PluginInstall, PluginRefusalKind, PluginStatePort, PluginsPort};
use bw_plugin_host::lifecycle::{Unavailable, is_device_or_share};
use bw_testkit::fakes::MemoryState;

const INIT: &str = "lifecycle@1.0.0-rc.1|init";
/// Each plugin's `shutdown` at exit, all at once (PLUGINS §8.1).
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
/// `init`'s default timeout (PLUGINS §3.2).
const INIT_TIMEOUT: Duration = Duration::from_secs(10);

#[tokio::test]
async fn a_required_capability_this_engine_does_not_provide_refuses_the_install() {
    let plugins = Plugins::new();

    let refusal = plugins
        .install(&Guest::new().build(), "[capabilities]\nnotify = {}")
        .await
        .expect_err("refused");

    assert_eq!(refusal.kind, PluginRefusalKind::UnsupportedCapability);
    assert_eq!(refusal.capability, Some(Capability::Notify));
    assert_eq!(
        refusal.message,
        "it needs a newer version of Bitwire to show notifications"
    );
    assert_eq!(
        plugins.state.plugin(&id()).await.expect("store"),
        None,
        "nothing stored"
    );
}

#[tokio::test]
async fn an_export_of_the_wrong_type_refuses_the_install_and_nothing_is_stored() {
    let plugins = Plugins::new();

    let refusal = plugins
        .install(&crate::support::component_with_mistyped_resolve(), "")
        .await
        .expect_err("refused");

    assert_eq!(
        refusal.kind,
        PluginRefusalKind::InvalidPackage,
        "{}",
        refusal.message
    );
    assert_eq!(plugins.state.plugin(&id()).await.expect("store"), None);
    assert_eq!(plugins.lifecycle.list().await.expect("listed"), Vec::new());
}

/// Opens both ends of the named pipe at `path` without waiting, so that
/// opening it again never waits whatever flags it is opened with.
#[cfg(unix)]
fn hold_both_ends(path: &std::path::Path) -> [std::fs::File; 2] {
    use std::os::unix::fs::OpenOptionsExt;
    let open = |is_writer: bool| {
        std::fs::OpenOptions::new()
            .read(!is_writer)
            .write(is_writer)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
            .expect("an end of the pipe opens")
    };
    let reader = open(false);
    [reader, open(true)]
}

/// The pipe's other ends are held open, so a broken check fails this test
/// rather than leaving it waiting; that a pipe with no writer opens at once
/// is the unit test beside the opening code.
#[cfg(unix)]
#[tokio::test]
async fn a_named_pipe_is_refused_as_not_a_file() {
    let plugins = Plugins::new();
    let pipe = plugins.write("", &[]).with_file_name("pipe.bwx");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo runs").success(), "pipe made");
    let _ends = hold_both_ends(&pipe);

    let refusal = plugins.lifecycle.inspect(pipe).await.expect_err("refused");

    assert_eq!(refusal.kind, PluginRefusalKind::UnreadablePath);
    assert_eq!(refusal.message, "the path is not a file");
}

#[test]
fn windows_devices_and_network_shares_are_recognised() {
    for path in [
        r"\\server\share\a.bwx",
        r"\\?\C:\a.bwx",
        r"\\.\pipe\a",
        "//server/a.bwx",
        r"C:\x\NUL.bwx",
        "con",
        "COM1",
        r"C:\LPT9 .bwx",
    ] {
        assert!(is_device_or_share(path), "{path}");
    }
    for path in [
        r"C:\plugins\a.bwx",
        r"C:\console.bwx",
        "COM10.bwx",
        "/home/a/null.bwx.d/b.bwx",
    ] {
        assert!(!is_device_or_share(path), "{path}");
    }
}

#[tokio::test]
async fn without_a_host_nothing_is_listed_and_every_change_says_why() {
    let plugins = Unavailable::new("no compiler for this machine");
    let install = PluginInstall {
        path: "/a.bwx".into(),
        package_hash: String::new(),
        can_sideload: true,
    };

    let refusal = plugins.install(install).await.expect_err("refused");

    assert!(plugins.list().await.expect("listed").is_empty());
    assert_eq!(refusal.kind, PluginRefusalKind::HostUnavailable);
    assert!(
        refusal.message.contains("no compiler for this machine"),
        "{}",
        refusal.message
    );
}

/// Three plugins stored on: one whose `init` never returns, one whose
/// `init` traps, and one that starts. The list answers while the first holds
/// the resume, which then ends at its timeout on the test's clock and goes
/// on past the trap.
#[tokio::test]
async fn resuming_goes_on_past_plugins_that_do_not_start_and_lists_meanwhile() {
    let plugins = Plugins::new();
    plugins
        .stored(
            "dev.example.a",
            &Guest::new().body(INIT, "(loop (br 0))\n unreachable").build(),
        )
        .await;
    plugins
        .stored("dev.example.b", &Guest::new().body(INIT, "unreachable").build())
        .await;
    plugins.stored("dev.example.c", &Guest::new().build()).await;

    let mut resume = std::pin::pin!(plugins.lifecycle.resume());
    let listed = tokio::select! {
        biased;
        _ = &mut resume => panic!("resumed before the endless init timed out"),
        listed = async {
            plugins.clock.sleeping(|sleeper| sleeper.due - sleeper.started == INIT_TIMEOUT).await;
            plugins.lifecycle.list().await
        } => listed.expect("listed"),
    };
    plugins.clock.advance(INIT_TIMEOUT);
    let started = resume.await.expect("resumed");

    assert_eq!(listed.len(), 3, "listed during the resume");
    assert_eq!(started, ["dev.example.c".parse().expect("id")]);
    let statuses: Vec<_> = plugins
        .lifecycle
        .list()
        .await
        .expect("listed")
        .iter()
        .map(|view| view.status)
        .collect();
    let faulted = PluginStatus::Faulted;
    assert_eq!(statuses, [faulted, faulted, PluginStatus::Enabled]);
}

#[tokio::test]
async fn exiting_shuts_each_running_plugin_down() {
    let plugins = Plugins::new();
    let guest = Guest::new().data(crate::support::guest::DATA, "bye");
    let write = guest.import("bitwire:plugin/log", "write");
    let say = format!(
        "(call {write} (i32.const 2) (i32.const {}) (i32.const 3))",
        crate::support::guest::DATA
    );
    plugins
        .install(&guest.body("lifecycle@1.0.0-rc.1|shutdown", &say).build(), "")
        .await
        .expect("installed");

    plugins.lifecycle.shutdown().await;

    let said: Vec<String> = plugins
        .logs
        .lines(&id())
        .into_iter()
        .map(|line| line.message)
        .collect();
    assert_eq!(said, ["bye"]);
}

#[tokio::test]
async fn exiting_stops_every_plugin_at_once_within_one_timeout() {
    let plugins = Plugins::new();
    let looping = Guest::new()
        .body("lifecycle@1.0.0-rc.1|shutdown", "(loop (br 0))")
        .build();
    for plugin in ["dev.example.one", "dev.example.two"] {
        plugins.stored(plugin, &looping).await;
    }
    assert_eq!(plugins.lifecycle.resume().await.expect("resumed").len(), 2);

    let mut exit = std::pin::pin!(plugins.lifecycle.shutdown());
    let first = poll_once(&mut exit).await;
    plugins.clock.advance(SHUTDOWN_TIMEOUT);
    let second = poll_once(&mut exit).await;

    assert!(first.is_pending(), "both shutdowns run");
    assert!(
        second.is_ready(),
        "both end at the one timeout, not one after the other"
    );
    for plugin in ["dev.example.one", "dev.example.two"] {
        let id: PluginId = plugin.parse().expect("id");
        let said: Vec<String> = plugins
            .logs
            .lines(&id)
            .into_iter()
            .map(|line| line.message)
            .collect();
        assert_eq!(said.len(), 1, "{plugin}: {said:?}");
        assert!(said[0].starts_with("shutdown failed"), "{plugin}: {said:?}");
    }
}

#[tokio::test]
async fn a_plugin_whose_package_is_gone_stays_off_at_resume_and_says_why() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(WatchedState::new(state.clone(), Hold::LostPackages));
    let plugins = Plugins::reading(port, state);
    plugins
        .stored("dev.example.releases", &Guest::new().build())
        .await;

    let started = plugins.lifecycle.resume().await.expect("resumed");

    assert_eq!(started, Vec::new());
    let said: Vec<String> = plugins
        .logs
        .lines(&id())
        .into_iter()
        .map(|line| line.message)
        .collect();
    assert_eq!(said, ["it did not start: its package is missing"]);
    let listed = plugins.lifecycle.list().await.expect("listed");
    assert_eq!(listed[0].status, PluginStatus::Faulted);
}
