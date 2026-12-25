//! The socket's folder is private from the call that makes it (#310): no
//! folder `bind` makes is ever open to others, whatever the umask, and one
//! already there that others could write in is refused, not narrowed.
#![cfg(unix)]

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use bw_core::paths::Endpoint;
use bw_rpc::Listener;
use rustix::fs::Mode;

fn mode(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

/// Under umask `000` a folder made by `create_dir_all` and narrowed only
/// afterwards would be left open, as the one above the socket's is.
#[tokio::test]
async fn every_folder_bind_makes_is_closed_to_others_whatever_the_umask() {
    let dir = tempfile::tempdir().expect("temp dir");
    rustix::process::umask(Mode::empty());
    let runtime = dir.path().join("run");
    let folder = runtime.join("bitwire");

    let listener = Listener::bind(&Endpoint::Socket(folder.join("rpc.sock"))).expect("bind");

    assert_eq!(mode(&folder), 0o700, "the socket's folder");
    assert_eq!(
        mode(&runtime) & 0o022,
        0,
        "the folder above: {:o}",
        mode(&runtime)
    );
    drop(listener);
}

/// Others could have put anything in it, so it is neither used nor changed.
#[tokio::test]
async fn the_users_folder_that_others_could_write_in_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("bitwire");
    fs::create_dir(&folder).expect("an earlier folder");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).expect("open it");
    let socket = folder.join("rpc.sock");

    let bound = Listener::bind(&Endpoint::Socket(socket.clone())).map(drop);

    let error = bound.expect_err("bound in a folder others could write in");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
    assert_eq!(mode(&folder), 0o777, "changed");
    assert!(!socket.exists(), "a socket was bound in it");
}
