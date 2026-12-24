//! Unix modes, exact. Each test that makes something sets the process's
//! umask, which every mode given at creation passes through: the usual
//! `022`, or one that takes an owner bit away, which only a mode given at
//! creation shows (a mode set afterwards ignores the umask); that umask is
//! set after the temporary folder is made, which it would lock. The umask
//! is the process's, so those tests take one lock and put it back.

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use bw_private::{Folder, Refusal, create_dir_private, create_file_private, ensure_dir_private};
use rustix::fs::Mode;

static UMASK: Mutex<()> = Mutex::new(());

/// The umask set until dropped, then the one before.
struct Umask {
    earlier: Mode,
    _held: MutexGuard<'static, ()>,
}

impl Drop for Umask {
    fn drop(&mut self) {
        rustix::process::umask(self.earlier);
    }
}

fn umask(mask: rustix::fs::RawMode) -> Umask {
    let held = UMASK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    Umask {
        earlier: rustix::process::umask(Mode::from_raw_mode(mask)),
        _held: held,
    }
}

fn usual_umask() -> Umask {
    umask(0o022)
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

fn folder_with(mode: u32) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::create_dir(&path).expect("an earlier folder");
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("set its mode");
    (dir, path)
}

#[test]
fn a_new_folder_is_owner_only() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    create_dir_private(&path).expect("make the folder");

    assert_eq!(mode(&path), 0o700);
}

#[test]
fn a_new_folder_has_its_mode_from_the_moment_it_is_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let _umask = umask(0o100);
    let path = dir.path().join("data");

    create_dir_private(&path).expect("make the folder");

    assert_eq!(mode(&path), 0o600, "the mode was set after the folder was made");
}

#[test]
fn folders_missing_above_it_are_made_as_the_system_makes_them() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("above").join("data");

    create_dir_private(&path).expect("make the folders");

    assert_eq!(mode(&path), 0o700);
    assert_eq!(mode(&dir.path().join("above")), 0o755);
}

#[test]
fn a_folder_already_there_is_left_as_it_is_when_made() {
    let _umask = usual_umask();
    let (_dir, path) = folder_with(0o755);

    create_dir_private(&path).expect("find the folder");

    assert_eq!(mode(&path), 0o755);
}

#[test]
fn a_file_where_the_folder_goes_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::write(&path, "").expect("a file in the way");

    let made = create_dir_private(&path);
    let ensured = ensure_dir_private(&path);

    assert_eq!(made.map_err(|error| error.kind()), Err(ErrorKind::AlreadyExists));
    assert!(matches!(ensured, Err(Refusal::NotMade(_))), "{ensured:?}");
}

#[test]
fn a_new_folder_is_made_and_found_owner_only() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let ensured = ensure_dir_private(&path);

    assert!(matches!(ensured, Ok(Folder::Made)), "{ensured:?}");
    assert_eq!(mode(&path), 0o700);
}

#[test]
fn an_open_folder_of_the_users_is_made_owner_only() {
    let (_dir, path) = folder_with(0o755);

    let ensured = ensure_dir_private(&path);

    assert!(matches!(ensured, Ok(Folder::Repaired)), "{ensured:?}");
    assert_eq!(mode(&path), 0o700);
}

#[test]
fn an_owner_only_folder_is_left_as_it_is() {
    let (_dir, path) = folder_with(0o700);

    let ensured = ensure_dir_private(&path);

    assert!(matches!(ensured, Ok(Folder::Kept)), "{ensured:?}");
    assert_eq!(mode(&path), 0o700);
}

#[test]
fn a_tighter_folder_is_not_loosened() {
    let (_dir, path) = folder_with(0o500);

    let ensured = ensure_dir_private(&path);

    assert!(matches!(ensured, Ok(Folder::Kept)), "{ensured:?}");
    assert_eq!(mode(&path), 0o500);
}

#[test]
fn a_new_file_is_owner_only_and_open_for_writing() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");

    let mut file = create_file_private(&path).expect("make the file");
    file.write_all(b"secret").expect("write");

    assert_eq!(mode(&path), 0o600);
    assert_eq!(fs::read(&path).expect("read"), b"secret");
}

#[test]
fn a_new_file_has_its_mode_from_the_moment_it_is_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let _umask = umask(0o200);
    let path = dir.path().join("rpc.token");

    create_file_private(&path).expect("make the file");

    assert_eq!(mode(&path), 0o400, "the mode was set after the file was made");
}

#[test]
fn a_file_already_there_is_refused_and_left_as_it_is() {
    let _umask = usual_umask();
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
