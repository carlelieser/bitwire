//! What a client trusts before it sends the engine anything (A-167): a
//! data folder the engine's walk refuses is not read; a token or record
//! that is a link, a FIFO, or open to others is refused; and a program at
//! the endpoint that runs as another user is sent nothing.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use bw_core::api::ClientInfo;
use bw_core::exit::Refusal;
use bw_core::paths::{self, Endpoint};
use bw_rpc_client::{Client, Connection, Distrust, PeerCheck, ThisUser, location, read_token};
use tokio::io::AsyncReadExt;
use tokio::net::UnixListener;

use crate::support::write_private;

/// A data folder holding a private token, in a folder of `mode`.
fn data_in(mode: u32) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let open = dir.path().join("open");
    std::fs::create_dir(&open).expect("the folder above");
    let data = open.join("data");
    std::fs::create_dir(&data).expect("the data folder");
    write_private(&paths::token(&data), "t");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(mode)).expect("its mode");
    (dir, data)
}

/// The refusal and reason `error` carries as a distrusted folder.
fn folder_refusal(error: &std::io::Error) -> (Refusal, String) {
    match Distrust::of(error) {
        Some(Distrust::Folder { refusal, reason, .. }) => (*refusal, reason.clone()),
        other => panic!("not a refused folder: {other:?} ({error})"),
    }
}

#[test]
fn a_data_folder_others_could_replace_is_not_read() {
    let (_dir, data) = data_in(0o777);

    let token = read_token(&data).expect_err("refused");
    let record = location::endpoints(&data).expect_err("refused");

    assert_eq!(folder_refusal(&token).0, Refusal::OthersCanChange);
    assert_eq!(folder_refusal(&record).0, Refusal::OthersCanChange);
    assert_eq!(
        Distrust::of(&token).map(Distrust::kind),
        Some("others_can_change")
    );
}

#[test]
fn a_token_that_is_a_link_a_fifo_or_open_to_others_is_refused_by_what_it_is() {
    let (_dir, data) = data_in(0o700);
    let token = paths::token(&data);
    let elsewhere = data.join("elsewhere");
    write_private(&elsewhere, "t");
    let refusal = |make: &dyn Fn()| {
        std::fs::remove_file(&token).expect("remove the token");
        make();
        folder_refusal(&read_token(&data).expect_err("refused"))
    };

    let linked = refusal(&|| std::os::unix::fs::symlink(&elsewhere, &token).expect("a link"));
    let fifo = refusal(&|| mkfifo(&token));
    let open = refusal(&|| {
        write_private(&token, "t");
        std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o644))
            .expect("a file others may read");
    });

    let not_private = Refusal::DataFolderNotPrivate;
    assert_eq!(
        linked,
        (
            not_private,
            "its rpc.token is refused: it is not a regular file".to_owned()
        )
    );
    assert_eq!(
        fifo,
        (
            not_private,
            "its rpc.token is refused: it is not a regular file".to_owned()
        )
    );
    assert_eq!(
        open,
        (
            not_private,
            "its rpc.token is refused: other users of this computer can open it".to_owned()
        )
    );
}

#[test]
fn a_data_folder_not_there_is_not_made_and_reads_as_absent() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");

    let token = read_token(&data).expect_err("no token");

    assert_eq!(token.kind(), std::io::ErrorKind::NotFound);
    assert!(Distrust::of(&token).is_none());
    assert_eq!(location::endpoints(&data).expect("no record").len(), 1);
    assert!(!data.exists(), "made the data folder");
}

/// #565: a refused file ends with the engine's own status for a data
/// folder it couldn't read or make private, and is named by its role,
/// never by a path, so error text and logs carry no home folder.
#[test]
fn a_refused_file_has_the_engines_status_and_is_named_by_its_role_alone() {
    let (_dir, data) = data_in(0o700);
    let record = data.join(paths::ENDPOINT_RECORD);
    mkfifo(&record);
    std::fs::set_permissions(paths::token(&data), std::fs::Permissions::from_mode(0o644))
        .expect("a token others may read");

    let token = read_token(&data).expect_err("refused");
    let endpoint = location::endpoints(&data).expect_err("refused");

    for (error, role) in [(&token, paths::TOKEN), (&endpoint, paths::ENDPOINT_RECORD)] {
        let (refusal, reason) = folder_refusal(error);
        assert_eq!(
            refusal.data_folder_status(),
            Some(bw_core::exit::DATA_FOLDER_NOT_PRIVATE)
        );
        assert!(
            reason.starts_with(&format!("its {role} is refused: ")),
            "{reason}"
        );
        let said = format!("{reason} {error} {}", Distrust::of(error).expect("a distrust"));
        assert!(!said.contains('/'), "a path in {said}");
    }
}

/// #565, the Architect's second condition: a client walks again at every
/// read, so a folder it found absent and that then appears under a folder
/// others can change is refused, never read as still absent.
#[test]
fn a_folder_read_as_absent_is_walked_again_at_the_next_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let open = dir.path().join("open");
    let data = open.join("data");

    let first = read_token(&data).expect_err("no folder yet");
    std::fs::create_dir_all(&data).expect("the data folder");
    write_private(&paths::token(&data), "t");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).expect("open above");
    let again = read_token(&data).expect_err("refused");

    assert_eq!(first.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(folder_refusal(&again).0, Refusal::OthersCanChange);
}

fn mkfifo(path: &Path) {
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo {}", path.display());
}

/// Tells every program it is another user's.
struct AnotherUser;

impl PeerCheck for AnotherUser {
    fn is_this_users(&self, _: &Connection) -> std::io::Result<bool> {
        Ok(false)
    }
}

fn me() -> ClientInfo {
    ClientInfo {
        name: "test".into(),
        version: "0".into(),
    }
}

#[tokio::test]
async fn another_users_program_at_the_endpoint_is_sent_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let socket = dir.path().join("rpc.sock");
    let listener = UnixListener::bind(&socket).expect("bind");
    let endpoint = Endpoint::Socket(socket);

    let connected = Client::connect_checked(&endpoint, &AnotherUser).await;

    let error = connected.map(|_| ()).expect_err("refused");
    let (mut accepted, _) = listener.accept().await.expect("the connection");
    let mut received = Vec::new();
    accepted
        .read_to_end(&mut received)
        .await
        .expect("read until closed");
    assert!(received.is_empty(), "sent {} bytes", received.len());
    assert!(
        matches!(Distrust::of(&error), Some(Distrust::EngineNotYours { endpoint: refused }) if *refused == endpoint),
        "{error}"
    );
    assert_eq!(Distrust::of(&error).map(Distrust::kind), Some("engine_not_yours"));
}

#[tokio::test]
async fn this_users_program_at_the_endpoint_is_said_hello() {
    let dir = tempfile::tempdir().expect("temp dir");
    let socket = dir.path().join("rpc.sock");
    let listener = UnixListener::bind(&socket).expect("bind");

    let mut client = Client::connect_checked(&Endpoint::Socket(socket), &ThisUser)
        .await
        .expect("this user's program");
    let hello = tokio::spawn(async move { client.hello("t", me()).await.map(|_| ()) });

    let (mut accepted, _) = listener.accept().await.expect("the connection");
    let mut header = [0; 4];
    accepted.read_exact(&mut header).await.expect("a request");
    let mut body = vec![0; bw_core::api::frame_len(header).expect("a frame")];
    accepted.read_exact(&mut body).await.expect("its body");
    assert!(String::from_utf8_lossy(&body).contains("api.hello"));
    drop(accepted);
    assert!(
        hello.await.expect("the hello").is_err(),
        "answered without an engine"
    );
}
