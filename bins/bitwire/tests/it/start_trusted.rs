//! What the CLI trusts before it sends the engine anything (A-167), and
//! the settings file an engine refuses as others could change it (P-136):
//! each told in its own sentence, naming what this run asked for, with no
//! path from the engine's piped stderr.

use std::time::Duration;

use bw_core::exit::{Part, Refused};

use crate::support::Ran;
use crate::support::launcher::{Scripted, get, start};

/// Far past every deadline and poll here; in paused time it costs nothing.
const BOUND: Duration = Duration::from_secs(3_600);

async fn get_paused<L: bitwire::Launch>(data_dir: &std::path::Path, start: bitwire::Start<L>) -> Ran {
    let ran = tokio::time::timeout(BOUND, get(data_dir, start)).await;
    ran.expect("the run ends by its own deadlines")
}

/// An engine that refused its settings file's `part` as `bitwired` says
/// it on a pipe.
fn refused_settings(part: Part) -> Scripted {
    let said = format!(
        "{}\n",
        Refused::config(part, "other people on this computer can change it").line()
    );
    assert!(
        !said.contains('/') && !said.contains('\\'),
        "a path on a pipe: {said}"
    );
    Scripted::Ends(bitwire::Exited { code: Some(83), said })
}

#[tokio::test(start_paused = true)]
async fn a_settings_file_others_can_change_is_named_in_the_folder_this_run_asked_for() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");

    let file = get_paused(&data, start(refused_settings(Part::File), 10)).await;
    let folder = get_paused(&data, start(refused_settings(Part::Folder), 10)).await;

    assert_eq!(
        (file.code, file.err),
        (
            3,
            format!(
                "error: Bitwire didn't start because other people on this computer can change its settings file, {}. Have its permissions set so only your account can change it, or start with default settings.\n",
                data.join("config.toml").display()
            )
        )
    );
    assert_eq!(
        (folder.code, folder.err),
        (
            3,
            format!(
                "error: Bitwire didn't start because other people on this computer can change the folder of its settings file, {}. Have its permissions set so only your account can change it, or start with default settings.\n",
                data.display()
            )
        )
    );
}

/// The CLI's own walk refuses the folder before it reads the record or
/// the token in it, by the status and sentence the engine's start gives
/// it, and starts no engine.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_data_folder_others_could_replace_is_refused_before_anything_in_it_is_read() {
    use std::os::unix::fs::PermissionsExt;

    use crate::support::launcher::Counted;

    let dir = tempfile::tempdir().expect("temp dir");
    let open = dir.path().join("open");
    let data = open.join("data");
    std::fs::create_dir_all(&data).expect("the data folder");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).expect("open it");
    let launcher = Counted::new(Scripted::Nothing);

    let ran = get_paused(&data, start(&launcher, 3)).await;

    assert_eq!(
        (ran.code, ran.err),
        (
            83,
            format!(
                "error: Bitwire didn't start because other people on this computer can change its data folder, {}. Choose a folder inside your home folder, or have its permissions set so only your account can change it.\n",
                data.display()
            )
        )
    );
    assert_eq!(launcher.launches(), 0, "started an engine");
}

/// A token another could have put there is not sent anywhere.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_token_others_may_read_is_refused_by_the_data_folders_sentence() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;

    use crate::support::fake::{serve, welcome};

    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    serve(&data, "t", Arc::new(|request, _| Some(welcome(request))));
    let token = bw_core::paths::token(&data);
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o644)).expect("open it");

    let ran = get_paused(&data, start(Scripted::Nothing, 3)).await;

    assert_eq!(
        (ran.code, ran.err),
        (
            81,
            format!(
                "error: Bitwire didn't start because it couldn't make its data folder, {}, private to your account: its rpc.token is refused: other users of this computer can open it.\n\
                 hint: open Bitwire and choose Restart engine, then try again.\n",
                data.display()
            )
        )
    );
}
