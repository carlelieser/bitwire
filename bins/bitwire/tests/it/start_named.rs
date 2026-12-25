//! An engine this run started names no path on its stderr, a pipe
//! (A-140): the CLI names the folders it asked for in their roles' place,
//! so a refusal still names the full path of what it is about (FEATURES
//! F-7.3).

use std::time::Duration;

use crate::support::Ran;
use crate::support::launcher::{Scripted, get, get_verbose, start};

/// Far past every deadline and poll here; in paused time it costs nothing.
const BOUND: Duration = Duration::from_secs(3_600);

async fn get_paused<L: bitwire::Launch>(data_dir: &std::path::Path, start: bitwire::Start<L>) -> Ran {
    let ran = tokio::time::timeout(BOUND, get(data_dir, start)).await;
    ran.expect("the run ends by its own deadlines")
}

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
        depth: None,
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
        depth: None,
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

#[tokio::test(start_paused = true)]
async fn a_refused_data_folder_is_the_product_owners_sentence_naming_the_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let said = "bitwired: refused: {\"kind\":\"data_folder_not_private\",\"reason\":\"Permission denied (os error 13)\"}\n\
                bitwired: the data folder is refused (data_folder_not_private): Permission denied (os error 13)\n";

    let ran = get_paused(&data, start(ended(81, said), 10)).await;

    let sentence = format!(
        "error: Bitwire didn't start because it couldn't make its data folder, {}, private to your account: Permission denied (os error 13).\n",
        data.display()
    );
    assert_eq!((ran.code, ran.err), (3, sentence));
}

/// A link above the folder is told by the marked line's kind, and named by
/// the path the CLI rebuilds from the folder it asked for and the link's
/// depth, as the line holds no path; the folder itself, or the link its
/// path ends in, is P-83's sentence (P-134, E1, E2).
#[tokio::test(start_paused = true)]
async fn a_link_of_another_users_above_the_folder_is_named_beside_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let above = bw_core::exit::Refused {
        kind: Some(bw_core::exit::Refusal::ForeignLinkAbove),
        reason: "a link on the way to it is another user's".into(),
        depth: Some(1),
    };
    let itself = "bitwired: refused: {\"kind\":\"data_folder_foreign\",\"reason\":\"it belongs to another user of this computer\"}\n";

    let of_link = get_paused(&data, start(ended(80, &format!("{}\n", above.line())), 10)).await;
    let of_folder = get_paused(&data, start(ended(80, itself), 10)).await;

    let (data, link) = (data.display(), dir.path().display());
    assert_eq!(
        of_link.err,
        format!(
            "error: Bitwire can't use its data folder, {data}, because {link}, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed.\n"
        )
    );
    assert_eq!(
        of_folder.err,
        format!(
            "error: Bitwire can't use its data folder, {data}, because it belongs to another user of this computer.\n"
        )
    );
}
