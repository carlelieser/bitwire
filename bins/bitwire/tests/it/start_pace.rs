//! How long the CLI waits for an engine it started and how often it starts
//! it again, in paused time (ARCHITECTURE §2), by the rule the desktop
//! follows too (`bw_rpc_client::start::Wait`).

use crate::support;

use std::time::Duration;

use crate::support::launcher::{Counted, DEADLINES, Scripted, get};
use bitwire::{Exited, Start};
use bw_rpc_client::start::Pace;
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

// The wait's last try comes right after a start again, before that engine
// has ended; the end still names the one holding the folder.
#[tokio::test(start_paused = true)]
async fn the_wait_names_the_engine_holding_the_folder_whatever_its_last_try_met() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let launcher = held_elsewhere();
    let start = Start {
        launcher: &launcher,
        pace: Pace {
            attempts: 6,
            ..Pace::default()
        },
        deadlines: DEADLINES,
    };

    let ran = tokio::time::timeout(BOUND, get(&data, start)).await;

    let ran = ran.expect("the run ends by its own wait");
    assert_eq!(launcher.launches(), 2, "the last try follows a start again");
    let endpoint = bw_rpc_client::location::endpoint(&data).expect("the record read");
    let shown = match endpoint {
        bw_core::paths::Endpoint::Socket(path) => path.display().to_string(),
        bw_core::paths::Endpoint::Pipe(name) => name,
    };
    let held = format!(
        "error: an engine holds {} but does not listen at {shown}\n\
         hint: stop that engine, then run the command again.\n",
        data.display()
    );
    assert_eq!((ran.code, ran.err), (3, held));
}

// The fake closes each connection before the hello is answered, as an
// engine on its way out does; the engine started never listens, so no
// try after its launch starts another.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn an_engine_that_closes_the_connection_unanswered_is_replaced_after_the_pause() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    support::fake::serve_closing(&data);
    let launcher = Counted::new(Scripted::Nothing);
    let start = Start {
        launcher: &launcher,
        pace: Pace {
            attempts: 10,
            ..Pace::default()
        },
        deadlines: DEADLINES,
    };
    let began = Instant::now();

    let ran = tokio::time::timeout(BOUND, get(&data, start)).await;

    assert_eq!(ran.expect("the run ends by its own wait").code, 3);
    let launched: Vec<Duration> = launcher.launched().iter().map(|at| *at - began).collect();
    assert_eq!(launched, [Duration::from_millis(500)]);
}
