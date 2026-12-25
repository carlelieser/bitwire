//! An engine this run started names no path on its stderr, a pipe
//! (A-140): the CLI names the folders it asked for in their roles' place,
//! so a refusal still names the full path of what it is about (FEATURES
//! F-7.3).

use std::time::Duration;

use crate::support::launcher::{Scripted, get, get_verbose, start};

/// Far past every deadline and poll here; in paused time it costs nothing.
const BOUND: Duration = Duration::from_secs(3_600);

fn ended(code: i32, said: &str) -> Scripted {
    Scripted::Ends(bitwire::Exited {
        code: Some(code),
        said: said.to_owned(),
    })
}

/// What `bitwired` says on a pipe when it refuses `config.toml`.
fn refused_file() -> String {
    let refused = bw_core::exit::Refused {
        kind: Some(bw_core::exit::Refusal::InvalidConfigFile),
        reason: "config.toml in the data folder: line 2, column 1: connections.per_job must be from 1 to 32"
            .into(),
    };
    format!(
        "{}\nbitwired: invalid settings: config.toml in the data folder: line 2, column 1: \
         connections.per_job must be from 1 to 32\n",
        refused.line()
    )
}

#[tokio::test(start_paused = true)]
async fn a_refused_config_file_is_named_in_the_folder_this_run_asked_for() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");

    let ran = tokio::time::timeout(BOUND, get_verbose(&data, start(ended(78, &refused_file()), 10))).await;

    let ran = ran.expect("the run ends by its own deadlines");
    let file = data.join("config.toml");
    let named = format!(
        "{}: line 2, column 1: connections.per_job must be from 1 to 32",
        file.display()
    );
    assert_eq!(
        ran.err,
        format!(
            "bitwire: the engine said: invalid settings: {named}\n\
             error: the engine didn't start: it refused its settings: {named}\n\
             hint: correct the setting it names, then run the command again.\n"
        )
    );
}

/// The CLI names the data folder it asked for (A-140 Q4).
#[tokio::test(start_paused = true)]
async fn a_data_folder_not_made_is_named_by_the_folder_this_run_asked_for() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let refused = bw_core::exit::Refused {
        kind: None,
        reason: "could not create the data folder: permission denied".into(),
    };
    let said = format!("{}\n", refused.line());

    let ran = tokio::time::timeout(BOUND, get(&data, start(ended(1, &said), 10))).await;

    let ran = ran.expect("the run ends by its own deadlines");
    assert_eq!(
        ran.err,
        format!(
            "error: the engine didn't start: it stopped: could not create {}: permission denied\n",
            data.display()
        )
    );
}
