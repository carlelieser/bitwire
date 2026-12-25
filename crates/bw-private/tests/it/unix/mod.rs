//! Unix modes, exact. Every test sets the process's umask, which every mode
//! given at creation passes through: the usual `022`, or one that takes an
//! owner bit away, which only a mode given at creation shows (a mode set
//! afterwards ignores the umask); that umask is set after the temporary
//! folder is made, which it would lock. The umask is the process's, so
//! every test takes one lock for it and puts it back: the file holds under
//! threads as under nextest's process per test.

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use bw_private::{Ensured, Folder, Refusal, create_dir_private, create_file_private, ensure_dir_private};
use rustix::fs::Mode;

mod checked;
mod others;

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

impl Umask {
    /// Another umask, while the lock is still held.
    fn set(&self, mask: rustix::fs::RawMode) {
        rustix::process::umask(Mode::from_raw_mode(mask));
    }
}

/// The lock, with the usual umask `022` until [`Umask::set`] changes it.
fn usual_umask() -> Umask {
    let held = UMASK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    Umask {
        earlier: rustix::process::umask(Mode::from_raw_mode(0o022)),
        _held: held,
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

/// What `ensure_dir_private` found and did, or why it refused.
fn state_of(path: &Path) -> Result<Folder, Refusal> {
    ensure_dir_private(path).map(|Ensured { folder, .. }| folder)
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
fn a_new_folder_is_owner_only_whatever_the_umask() {
    let umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    umask.set(0o100);
    let path = dir.path().join("data");

    create_dir_private(&path).expect("make the folder");

    assert_eq!(mode(&path), 0o700, "the umask took the owner's own access");
}

#[test]
fn folders_missing_above_it_are_made_0755_whatever_the_umask() {
    let umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    umask.set(0o077);
    let above = dir.path().join("above");

    create_dir_private(&above.join("data")).expect("make the folders");

    assert_eq!(mode(&above), 0o755);
    assert_eq!(mode(&above.join("data")), 0o700);
}

/// A user whose group is their own commonly has the umask `002` (Fedora,
/// Ubuntu): a folder made as the system makes folders would let that group
/// write, and the start would refuse it.
#[test]
fn a_new_folder_under_umask_002_is_made_and_its_folders_above_closed() {
    let umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    umask.set(0o002);
    let local = dir.path().join(".local");
    let path = local.join("share").join("bitwire");

    let ensured = state_of(&path);

    assert!(matches!(ensured, Ok(Folder::Made)), "{ensured:?}");
    assert_eq!(mode(&local), 0o755);
    assert_eq!(mode(&local.join("share")), 0o755);
    assert_eq!(mode(&path), 0o700);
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
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::write(&path, "").expect("a file in the way");

    let made = create_dir_private(&path);
    let ensured = state_of(&path);

    assert_eq!(made.map_err(|error| error.kind()), Err(ErrorKind::AlreadyExists));
    assert!(matches!(ensured, Err(Refusal::NotMade(_))), "{ensured:?}");
}

#[test]
fn a_new_folder_is_made_and_found_owner_only() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let ensured = state_of(&path);

    assert!(matches!(ensured, Ok(Folder::Made)), "{ensured:?}");
    assert_eq!(mode(&path), 0o700);
}

#[test]
fn an_open_folder_of_the_users_is_made_owner_only() {
    let _umask = usual_umask();
    let (_dir, path) = folder_with(0o755);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Ok(Folder::Repaired)), "{ensured:?}");
    assert_eq!(mode(&path), 0o700);
}

#[test]
fn an_owner_only_folder_is_left_as_it_is() {
    let _umask = usual_umask();
    let (_dir, path) = folder_with(0o700);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Ok(Folder::Kept)), "{ensured:?}");
    assert_eq!(mode(&path), 0o700);
}

#[test]
fn a_tighter_folder_is_not_loosened() {
    let _umask = usual_umask();
    let (_dir, path) = folder_with(0o500);

    let ensured = state_of(&path);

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
    let umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    umask.set(0o200);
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

#[test]
fn a_repair_takes_nothing_from_the_owner() {
    let _umask = usual_umask();
    let (_dir, path) = folder_with(0o554);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Ok(Folder::Repaired)), "{ensured:?}");
    assert_eq!(mode(&path), 0o500);
}

#[test]
fn a_link_of_the_users_is_resolved_once_to_the_folder_it_names() {
    let _umask = usual_umask();
    let (dir, target) = folder_with(0o700);
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).expect("a link to the folder");

    let ensured = ensure_dir_private(&link).expect("the user's link");

    assert_eq!(ensured.folder, Folder::Kept);
    assert_eq!(
        ensured.path,
        fs::canonicalize(&target).expect("the folder's real path")
    );
}
