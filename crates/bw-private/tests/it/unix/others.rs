//! What others own or could change: another user's folder or link,
//! refused and left as they are; a folder others could write in; and the
//! folders above it. Run as root, every folder is root's own, so the
//! foreign ones are made here and given to `nobody`: no test is skipped.

use std::os::unix::fs::{MetadataExt, lchown, symlink};
use std::path::PathBuf;

use super::*;

/// The uid of `nobody`, another user on every Unix.
const NOBODY: u32 = 65_534;

fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

/// A folder of another user's that exists: as root, one made in `dir` and
/// given to `nobody`; else `/usr`, root's.
fn foreign_folder(dir: &Path) -> PathBuf {
    if !is_root() {
        return PathBuf::from("/usr");
    }
    let path = dir.join("theirs");
    fs::create_dir(&path).expect("a folder to give away");
    std::os::unix::fs::chown(&path, Some(NOBODY), Some(NOBODY)).expect("give it to nobody");
    path
}

/// A link of another user's that exists: as root, one made in `dir` and
/// given to `nobody`; else the system's own, root's: `/tmp` on macOS (to
/// `/private/tmp`), `/dev/fd` on Linux (to `/proc/self/fd`).
fn foreign_link(dir: &Path) -> PathBuf {
    if is_root() {
        let target = dir.join("target");
        fs::create_dir(&target).expect("a folder to name");
        let link = dir.join("theirs");
        symlink(&target, &link).expect("a link to it");
        lchown(&link, Some(NOBODY), Some(NOBODY)).expect("give the link to nobody");
        return link;
    }
    PathBuf::from(if cfg!(target_os = "macos") {
        "/tmp"
    } else {
        "/dev/fd"
    })
}

#[test]
fn another_users_folder_is_refused_and_left_as_it_is() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let theirs = foreign_folder(dir.path());
    let before = fs::metadata(&theirs).expect("their folder");

    let ensured = state_of(&theirs);

    let after = fs::metadata(&theirs).expect("their folder");
    assert!(matches!(ensured, Err(Refusal::ForeignOwner)), "{ensured:?}");
    assert_eq!((after.mode(), after.uid()), (before.mode(), before.uid()));
}

#[test]
fn another_users_link_is_refused_and_neither_it_nor_what_it_names_changes() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let link = foreign_link(dir.path());
    let named = fs::read_link(&link).expect("a link");
    let before = fs::metadata(&link).expect("what it names").mode();

    let ensured = state_of(&link);

    assert!(matches!(ensured, Err(Refusal::ForeignOwner)), "{ensured:?}");
    assert_eq!(fs::read_link(&link).expect("still a link"), named);
    assert_eq!(fs::metadata(&link).expect("what it names").mode(), before);
}

/// Anyone may write in these, whatever their group: whether a group is the
/// user's own private one depends on the account, so the group's case is
/// `modes`'s, pure.
#[test]
fn a_folder_others_could_write_in_is_refused_and_left_as_it_is() {
    let _umask = usual_umask();
    let (_dir, path) = folder_with(0o707);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Err(Refusal::OthersCanChange)), "{ensured:?}");
    assert_eq!(mode(&path), 0o707);
}

/// The data folder, owner-only, in a folder of `mode`.
fn in_folder_of(mode: u32) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let above = dir.path().join("above");
    fs::create_dir(&above).expect("the folder above");
    let path = above.join("data");
    fs::create_dir(&path).expect("the data folder");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("owner-only");
    fs::set_permissions(&above, fs::Permissions::from_mode(mode)).expect("set its mode");
    (dir, path)
}

#[test]
fn a_folder_above_anyone_may_write_in_is_refused() {
    let _umask = usual_umask();
    let (_dir, path) = in_folder_of(0o777);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Err(Refusal::OthersCanChange)), "{ensured:?}");
}

#[test]
fn a_sticky_folder_above_like_tmp_passes() {
    let _umask = usual_umask();
    let (_dir, path) = in_folder_of(0o1777);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Ok(Folder::Kept)), "{ensured:?}");
}

/// Only root can give a folder above ours to another user, so this runs
/// with `--ignored` as root and counts as ignored otherwise; the rule
/// itself is `modes::a_folder_above_of_another_users_is_refused`.
#[test]
#[ignore = "needs root, to give the folder above to another user"]
fn a_folder_above_of_another_users_is_refused_as_root() {
    assert!(is_root(), "run as root: no other user's folder can hold ours");
    let _umask = usual_umask();
    let (_dir, path) = in_folder_of(0o755);
    let above = path.parent().expect("the folder above");
    std::os::unix::fs::chown(above, Some(NOBODY), Some(NOBODY)).expect("give it to nobody");

    let ensured = state_of(&path);

    assert!(matches!(ensured, Err(Refusal::OthersCanChange)), "{ensured:?}");
}
