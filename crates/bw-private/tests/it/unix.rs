//! Unix modes, exact. Each test sets its process's umask to the usual
//! `022`, which every mode given at creation passes through.

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use bw_private::{create_dir_private, create_file_private};
use rustix::fs::Mode;

fn usual_umask() {
    rustix::process::umask(Mode::from_raw_mode(0o022));
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

#[test]
fn a_new_folder_is_owner_only() {
    usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    create_dir_private(&path).expect("make the folder");

    assert_eq!(mode(&path), 0o700);
}

#[test]
fn folders_missing_above_it_are_made_as_the_system_makes_them() {
    usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("above").join("data");

    create_dir_private(&path).expect("make the folders");

    assert_eq!(mode(&path), 0o700);
    assert_eq!(mode(&dir.path().join("above")), 0o755);
}

#[test]
fn a_folder_already_there_is_left_as_it_is() {
    usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::create_dir(&path).expect("an earlier folder");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("open it");

    create_dir_private(&path).expect("find the folder");

    assert_eq!(mode(&path), 0o755);
}

#[test]
fn a_file_where_the_folder_goes_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::write(&path, "").expect("a file in the way");

    let made = create_dir_private(&path);

    assert_eq!(made.map_err(|error| error.kind()), Err(ErrorKind::AlreadyExists));
}

#[test]
fn a_new_file_is_owner_only_and_open_for_writing() {
    usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");

    let mut file = create_file_private(&path).expect("make the file");
    file.write_all(b"secret").expect("write");

    assert_eq!(mode(&path), 0o600);
    assert_eq!(fs::read(&path).expect("read"), b"secret");
}

#[test]
fn a_file_already_there_is_refused_and_left_as_it_is() {
    usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");
    fs::write(&path, "earlier").expect("an earlier file");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("open it");

    let made = create_file_private(&path);

    assert_eq!(
        made.map(drop).map_err(|error| error.kind()),
        Err(ErrorKind::AlreadyExists)
    );
    assert_eq!(mode(&path), 0o644);
    assert_eq!(fs::read(&path).expect("read"), b"earlier");
}
