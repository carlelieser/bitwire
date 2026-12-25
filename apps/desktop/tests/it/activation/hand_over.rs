//! A second start's hand-over to the running instance on the session bus.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bitwire_desktop::activation::{
    BusAddress, Handed, PATIENCE, SINGLE_INSTANCE_VERSION, SessionBus, bus_address, hand_over_within,
    with_token,
};
use bw_core::ports::ClockPort;

use super::fakes::{START, arguments};
use crate::clock::ManualClock;

#[test]
fn the_hand_over_calls_the_plugins_name_and_path() {
    let address = |name: &str, path: &str| BusAddress {
        name: name.to_owned(),
        path: path.to_owned(),
    };

    assert_eq!(
        bus_address("io.github.carlelieser.bitwire"),
        address(
            "io.github.carlelieser.bitwire.SingleInstance",
            "/io/github/carlelieser/bitwire/SingleInstance"
        )
    );
    assert_eq!(
        bus_address("app.my-tool"),
        address("app.my-tool.SingleInstance", "/app/my_tool/SingleInstance")
    );
}

/// A running instance that answers on `clock` after `delay`.
struct SlowInstance {
    clock: Arc<ManualClock>,
    delay: Duration,
}

#[async_trait]
impl SessionBus for SlowInstance {
    async fn execute_callback(&self, _handed: Handed) -> Result<(), String> {
        self.clock.sleep(self.delay).await;
        Ok(())
    }
}

fn handed() -> Handed {
    Handed {
        address: bus_address("io.github.carlelieser.bitwire"),
        argv: with_token(arguments(&[START]), Some("launcher-token")),
        cwd: "/".to_owned(),
    }
}

/// Whether the hand-over to an instance answering after `delay` went
/// through, and when the clock moved.
fn hand_over_to_one_answering_after(delay: Duration) -> (bool, Vec<Duration>) {
    let clock = Arc::new(ManualClock::new());
    let bus = SlowInstance {
        clock: Arc::clone(&clock),
        delay,
    };
    let mut waits = Vec::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let work = hand_over_within(&bus, clock.as_ref(), handed());
    let is_taken = runtime.block_on(clock.run(work, |wake| waits.push(wake)));
    (is_taken, waits)
}

#[test]
fn a_hand_over_not_answered_in_2_s_gives_way_to_the_plugins_call() {
    assert_eq!(
        hand_over_to_one_answering_after(Duration::from_secs(3)),
        (false, vec![Duration::from_secs(2)])
    );
    assert_eq!(PATIENCE, Duration::from_secs(2));
}

/// 64 times, each on a fresh runtime and clock: were the select not biased,
/// tokio would poll a random branch first, and the 2 s branch would win
/// about half of them.
#[test]
fn a_hand_over_answered_as_the_time_runs_out_is_taken() {
    for run in 0..64 {
        assert_eq!(
            hand_over_to_one_answering_after(PATIENCE),
            (true, vec![PATIENCE]),
            "run {run}"
        );
    }
}

#[test]
fn a_hand_over_answered_in_time_is_taken() {
    assert_eq!(
        hand_over_to_one_answering_after(Duration::from_secs(1)),
        (true, vec![Duration::from_secs(1)])
    );
}

#[test]
fn the_hand_over_matches_the_locked_single_instance_plugin() {
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"))
        .expect("Cargo.lock");
    let entry = lock
        .split("[[package]]")
        .find(|entry| entry.contains("name = \"tauri-plugin-single-instance\"\n"))
        .expect("the plugin in the lock file");
    let version = entry
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'));

    assert_eq!(
        version,
        Some(SINGLE_INSTANCE_VERSION),
        "activation::hand_over copies the single-instance plugin's D-Bus name, path, interface and method \
         (src/platform_impl/linux.rs); recheck them against the locked version, then change SINGLE_INSTANCE_VERSION"
    );
}
