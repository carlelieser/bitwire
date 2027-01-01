use std::time::Duration;

use crate::support::guest::{DATA, Guest, RESULT, byte, word};
use crate::support::host::{Harness, id, request};
use crate::support::lifecycle::Plugins;
use bw_core::api::plugin::PluginStatus;
use bw_core::plugin::PluginId;
use bw_core::ports::{ClockPort, DisabledReason, PluginStatePort, PluginsPort};
use bw_plugin_host::host::FaultKind;

const INIT: &str = "lifecycle@1.0.0-rc.1|init";
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
const CRASH_LOOP_FAULTS: usize = 5;

async fn disabled(plugins: &Plugins) -> Option<DisabledReason> {
    plugins
        .state
        .plugin(&id())
        .await
        .expect("store")
        .expect("stored")
        .disabled
}

fn said(plugins: &Plugins, plugin: &PluginId) -> Vec<String> {
    plugins
        .logs
        .lines(plugin)
        .into_iter()
        .map(|line| line.message)
        .collect()
}

async fn faulting(times: usize, gap: Duration) -> Plugins {
    let plugins = Plugins::new();
    let trapping = Guest::new().body(INIT, "unreachable").build();
    plugins.install(&trapping, "").await.expect("stored");
    for _ in 1..times {
        plugins.clock.advance(gap);
        plugins.lifecycle.enable(&id()).await.expect("enable answered");
    }
    plugins
}

#[tokio::test]
async fn an_init_that_returns_its_refusal_counts_as_a_fault() {
    let plugins = Plugins::new();
    let refuse = format!(
        "{}{}{} i32.const {RESULT}",
        byte(RESULT, 1),
        word(RESULT + 4, DATA),
        word(RESULT + 8, 2)
    );
    let guest = Guest::new().data(DATA, "no").body(INIT, &refuse);

    plugins.install(&guest.build(), "").await.expect("stored");

    let logs = plugins.lifecycle.logs(&id()).await.expect("logs");
    assert_eq!(logs.faults, 1);
}

#[tokio::test]
async fn five_faults_in_ten_minutes_turn_it_off_for_its_faults() {
    let four = faulting(4, Duration::from_secs(60)).await;
    let five = faulting(5, Duration::from_secs(60)).await;

    assert_eq!(disabled(&four).await, Some(DisabledReason::Failed));
    assert_eq!(disabled(&five).await, Some(DisabledReason::Faults));
    let last = said(&five, &id()).pop();
    assert_eq!(
        last.as_deref(),
        Some("turned off: it faulted too often in 10 minutes")
    );
}

#[tokio::test]
async fn faults_older_than_ten_minutes_do_not_count() {
    let plugins = faulting(5, Duration::from_secs(150)).await;

    assert_eq!(
        disabled(&plugins).await,
        Some(DisabledReason::Failed),
        "the first is 10 minutes old"
    );
    assert_eq!(plugins.lifecycle.logs(&id()).await.expect("logs").faults, 4);
}

#[tokio::test]
async fn a_stored_manifest_that_no_longer_reads_lists_as_faulted() {
    let plugins = Plugins::new();
    let mut record = plugins.stored("dev.example.a", &Guest::new().build()).await;
    plugins.stored("dev.example.b", &Guest::new().build()).await;
    record.manifest = "[plugin".to_owned();
    plugins.restored(record).await;

    let listed = plugins.lifecycle.list().await.expect("listed");

    assert_eq!(listed.len(), 2, "the other plugin is still listed");
    assert_eq!(
        (listed[0].name.as_str(), listed[0].status),
        ("dev.example.a", PluginStatus::Faulted)
    );
    assert!(
        listed[0]
            .description
            .starts_with("the stored manifest no longer reads"),
        "{}",
        listed[0].description
    );
}

#[tokio::test]
async fn a_package_that_is_not_the_one_installed_does_not_start() {
    let plugins = Plugins::new();
    let mut record = plugins.stored("dev.example.a", &Guest::new().build()).await;
    record.digest = "0".repeat(64);
    plugins.restored(record).await;

    let started = plugins.lifecycle.resume().await.expect("resumed");

    assert!(started.is_empty());
    let plugin = "dev.example.a".parse().expect("id");
    assert_eq!(
        said(&plugins, &plugin),
        ["it did not start: its stored package is not the one it was installed with"]
    );
}

/// The plugin's `shutdown` never returns, so the change is looked at while
/// the engine waits out its timeout: by then it is saved as off.
#[tokio::test]
async fn disabling_saves_the_change_before_the_plugin_stops() {
    let plugins = Plugins::new();
    let guest = Guest::new().body("lifecycle@1.0.0-rc.1|shutdown", "(loop (br 0))");
    plugins.install(&guest.build(), "").await.expect("installed");

    let plugin = id();
    let mut disable = std::pin::pin!(plugins.lifecycle.disable(&plugin));
    let saved = tokio::select! {
        biased;
        _ = &mut disable => panic!("disabled before shutdown timed out"),
        saved = async {
            plugins.clock.sleeping(|sleeper| sleeper.due - sleeper.started == SHUTDOWN_TIMEOUT).await;
            disabled(&plugins).await
        } => saved,
    };
    plugins.clock.advance(SHUTDOWN_TIMEOUT);
    disable.await.expect("disabled");

    assert_eq!(saved, Some(DisabledReason::User));
}

#[tokio::test]
async fn a_call_to_a_plugin_that_faulted_too_often_is_refused_as_crash_looping() {
    let harness = Harness::new();
    let mut instance = harness
        .start(&Guest::new().build(), "", &[])
        .await
        .expect("starts");
    for _ in 0..CRASH_LOOP_FAULTS {
        harness.activity.fault(&id(), harness.clock.now());
    }

    let refused = instance.resolve(&request()).await.expect_err("refused");

    assert_eq!(refused.kind, FaultKind::CrashLoop, "{}", refused.message);
}

#[tokio::test]
async fn fault_counts_last_24_hours_excludes_older_faults() {
    use bw_plugin_host::activity::Activities;
    use bw_testkit::fakes::ManualClock;
    use std::sync::Arc;

    let activity = Arc::new(Activities::default());
    let clock = Arc::new(ManualClock::new(crate::support::host::NOW));
    let plugin: PluginId = "dev.example.a".parse().expect("id");

    activity.fault(&plugin, clock.now());
    clock.advance(Duration::from_secs(23 * 60 * 60));
    activity.fault(&plugin, clock.now());
    assert_eq!(activity.fault_counts_24h(clock.now()), vec![(plugin.clone(), 2)]);

    clock.advance(Duration::from_secs(60 * 60));
    assert_eq!(activity.fault_counts_24h(clock.now()), vec![(plugin, 1)]);
}
