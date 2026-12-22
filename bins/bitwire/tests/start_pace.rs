//! How long the CLI waits for an engine it started and how often it starts
//! it again, in paused time (ARCHITECTURE §2), by the rule the desktop
//! follows too (`bw_rpc_client::start::Wait`).

mod support;

use std::time::Duration;

use bitwire::{Exited, Start};
use bw_rpc_client::start::Pace;
use support::launcher::{Counted, DEADLINES, Scripted, get};
use tokio::time::Instant;

/// Far past the wait, so a run that would wait for ever fails instead; in
/// paused time it costs nothing.
const BOUND: Duration = Duration::from_secs(3_600);

/// An engine that ends with 3 at once: another holds the data folder and
/// never listens.
fn held_elsewhere() -> Counted<Scripted> {
    Counted::new(Scripted::Ends(Exited {
        code: Some(3),
        said: "bitwired: another engine is already running with the data folder\n".to_owned(),
    }))
}

// The run follows its engine before each try, so it sees each end at the
// poll after the launch, then pauses 5 polls: a launch every 6 polls.
#[tokio::test(start_paused = true)]
async fn an_engine_held_elsewhere_is_started_again_after_each_pause_for_30_s() {
    let dir = tempfile::tempdir().expect("temp dir");
    let launcher = held_elsewhere();
    let start = Start {
        launcher: &launcher,
        pace: Pace::default(),
        deadlines: DEADLINES,
    };
    let began = Instant::now();

    let ran = tokio::time::timeout(BOUND, get(&dir.path().join("data"), start)).await;

    let ran = ran.expect("the run ends by its own wait");
    assert_eq!(began.elapsed(), Duration::from_secs(30));
    assert_eq!(launcher.launches(), 1 + 300 / 6);
    assert_eq!(ran.code, 3);
}
