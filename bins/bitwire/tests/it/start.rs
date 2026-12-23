//! Starting the engine when none listens, with the launcher injected, on
//! engines that are ready when tried. What decides each order is said
//! where it matters.

use crate::support;

use crate::support::launcher::{HeldOnce, InProcess, Scripted, get, start_now};

#[tokio::test]
async fn an_engine_the_launcher_starts_is_connected() {
    let dir = tempfile::tempdir().expect("temp dir");
    let launcher = InProcess::default();

    let ran = get(&dir.path().join("data"), start_now(launcher.clone(), 3)).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "8\n", ""));
    assert_eq!(launcher.started(), 1);
    launcher.stop().await;
}

#[tokio::test]
async fn a_launcher_that_fails_exits_3_with_the_reason() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fails = Scripted::Missing("bitwired");

    let ran = get(&dir.path().join("data"), start_now(fails, 3)).await;

    assert_eq!((ran.code, ran.out.as_str()), (3, ""));
    assert_eq!(
        ran.err,
        "error: Bitwire can't start the engine: bitwired: not found\n\
         hint: install bitwired beside bitwire or on the PATH.\n"
    );
}

// Both launches begin before either starts an engine (the barrier), and
// the one whose engine the other holds returns once that one listens, so
// whichever wins the data folder's lock, both runs see a listening engine.
#[tokio::test]
async fn two_runs_that_both_start_the_engine_both_connect() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let launcher = InProcess::together(2);

    let (first, second) = tokio::join!(
        get(&data, start_now(launcher.clone(), 3)),
        get(&data, start_now(launcher.clone(), 3))
    );

    assert_eq!((first.code, first.err.as_str()), (0, ""));
    assert_eq!((second.code, second.err.as_str()), (0, ""));
    assert_eq!(launcher.started(), 1);
    let refusals = launcher.refusals();
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, Some(3), "the second engine found the first one");
    launcher.stop().await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_token_this_user_may_not_read_is_not_an_absent_engine() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;

    use support::fake::{serve, welcome};

    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    serve(&data, "t", Arc::new(|request, _| Some(welcome(request))));
    let token = bw_core::paths::token(&data);
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    assert!(
        std::fs::read(&token).is_err(),
        "a user that may read every file runs this test"
    );

    let ran = get(&data, start_now(Scripted::Nothing, 3)).await;

    assert_eq!(ran.code, 3);
    let (error, hint) = ran.err.split_once('\n').expect("two lines");
    assert!(
        error.starts_with(&format!(
            "error: Bitwire can't read the engine's access token {}: ",
            token.display()
        )),
        "{error}"
    );
    assert_eq!(hint, "hint: run bitwire as the user the engine runs as.\n");
}

// The first launch ends with 3 and the holder lets go before it returns,
// so whenever the run starts the engine again the folder is free.
#[tokio::test]
async fn an_engine_that_found_the_folder_held_is_started_again_once_it_is_free() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let launcher = HeldOnce::holding(&data);

    let ran = get(&data, start_now(&launcher, 3)).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "8\n", ""));
    assert_eq!(launcher.launches(), 2);
    assert_eq!(launcher.engine.started(), 1);
    launcher.engine.stop().await;
}

// The fake closes each connection before the hello is answered, as an
// engine on its way out does; the engine started then rewrites the record
// before its launch returns, so the next try finds it.
#[cfg(unix)]
#[tokio::test]
async fn an_engine_that_closes_the_connection_unanswered_is_replaced_by_a_started_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    support::fake::serve_closing(&data);
    let launcher = InProcess::default();

    let ran = get(&data, start_now(launcher.clone(), 3)).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "8\n", ""));
    assert_eq!(launcher.started(), 1);
    launcher.stop().await;
}

/// The first line of what a run that could not start `program` said, and
/// its hint.
async fn not_started(data: &std::path::Path, program: std::path::PathBuf) -> (String, String) {
    let ran = get(data, start_now(bitwire::Process::new(program), 3)).await;
    assert_eq!((ran.code, ran.out.as_str()), (3, ""), "{}", ran.err);
    let (error, hint) = ran.err.split_once('\n').expect("an error line");
    (error.to_owned(), hint.to_owned())
}

#[tokio::test]
async fn a_program_that_is_not_there_is_to_be_installed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("bitwired");

    let (error, hint) = not_started(&dir.path().join("data"), program.clone()).await;

    let expected = format!("error: Bitwire can't start the engine: {}: ", program.display());
    assert!(error.starts_with(&expected), "{error}");
    assert_eq!(hint, "hint: install bitwired beside bitwire or on the PATH.\n");
}

#[cfg(unix)]
mod refused_by_the_system {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[tokio::test]
    async fn a_data_folder_that_cannot_be_created_is_named_with_its_own_hint() {
        let dir = tempfile::tempdir().expect("temp dir");
        let closed = dir.path().join("closed");
        std::fs::create_dir(&closed).expect("create folder");
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o500)).expect("chmod");
        let program = dir.path().join("bitwired");
        bw_testkit::executable::write_executable(&program, "#!/bin/sh\nexit 0\n");
        let data = closed.join("data");

        let (error, hint) = not_started(&data, program).await;

        let expected = format!(
            "error: Bitwire can't create the engine's data folder {}: ",
            data.display()
        );
        assert!(
            error.starts_with(&expected),
            "a user that may write anywhere runs this test: {error}"
        );
        assert_eq!(hint, "hint: pass --data-dir with a folder you may write to.\n");
    }

    #[tokio::test]
    async fn a_program_that_may_not_be_run_is_not_to_be_installed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let program = dir.path().join("bitwired");
        bw_testkit::executable::write_executable(&program, "#!/bin/sh\nexit 0\n");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o644)).expect("chmod");

        let (error, hint) = not_started(&dir.path().join("data"), program.clone()).await;

        let expected = format!("error: Bitwire can't start the engine: {}: ", program.display());
        assert!(error.starts_with(&expected), "{error}");
        assert_eq!(hint, "", "no hint to install what is there");
    }
}
