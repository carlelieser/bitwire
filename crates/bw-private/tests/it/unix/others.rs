//! What others own or could change: another user's folder or link,
//! refused and left as they are; a folder others could write in; and the
//! folders above it. Run as root, every folder is root's own, so the
//! foreign ones are made here and given to `nobody`: no test is skipped.

use std::os::unix::fs::{MetadataExt, lchown, symlink};
use std::path::PathBuf;

use bw_private::test_support::report_owner;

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

/// A link of the user's own on the way to the data folder is theirs to
/// re-point, so it is followed.
#[test]
fn the_users_own_link_above_the_folder_is_followed() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let real = dir.path().join("real");
    fs::create_dir(&real).expect("the folder it names");
    let link = dir.path().join("linked");
    symlink(&real, &link).expect("a link of the user's");

    let ensured = state_of(&link.join("data"));

    assert!(matches!(ensured, Ok(Folder::Made)), "{ensured:?}");
    assert!(real.join("data").is_dir(), "made in the folder it names");
}

/// Only root can give a link to another user, so this runs with
/// `--ignored` as root, on QA's guest; without root,
/// `another_users_link_above_the_folder_is_refused_naming_it` holds the
/// rule through the reported owner.
#[test]
#[ignore = "root: QA guest"]
fn another_users_link_above_the_folder_is_refused_naming_it_as_root() {
    assert!(is_root(), "run as root: no other user's link can be had");
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let link = foreign_link(dir.path());

    let ensured = state_of(&link.join("data"));

    assert!(
        matches!(&ensured, Err(Refusal::ForeignLinkAbove { link: at, depth: 1 }) if *at == link),
        "{ensured:?}"
    );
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
/// with `--ignored` as root, on QA's guest; without root,
/// `a_folder_above_reported_as_another_users_is_refused` holds the rule.
#[test]
#[ignore = "root: QA guest"]
fn a_folder_above_of_another_users_is_refused_as_root() {
    assert!(is_root(), "run as root: no other user's folder can hold ours");
    let _umask = usual_umask();
    let (_dir, path) = in_folder_of(0o755);
    let above = path.parent().expect("the folder above");
    std::os::unix::fs::chown(above, Some(NOBODY), Some(NOBODY)).expect("give it to nobody");

    let ensured = state_of(&path);

    assert!(matches!(ensured, Err(Refusal::OthersCanChange)), "{ensured:?}");
}

/// The link's owner as reported in place of the system's: the walk reads it
/// as another user's, as root's `lchown` would make it (#553).
#[test]
fn another_users_link_above_the_folder_is_refused_naming_it() {
    let _umask = usual_umask();
    let dir = tempfile::tempdir().expect("temp dir");
    let target = dir.path().join("target");
    fs::create_dir(&target).expect("a folder to name");
    let link = dir.path().join("theirs");
    symlink(&target, &link).expect("a link to it");
    report_owner(&link, NOBODY);

    let ensured = state_of(&link.join("data"));

    assert!(
        matches!(&ensured, Err(Refusal::ForeignLinkAbove { link: at, depth: 1 }) if *at == link),
        "{ensured:?}"
    );
    assert!(!target.join("data").exists(), "made under another user's link");
}

#[test]
fn a_folder_above_reported_as_another_users_is_refused() {
    let _umask = usual_umask();
    let (_dir, path) = in_folder_of(0o755);
    report_owner(path.parent().expect("the folder above"), NOBODY);

    let ensured = state_of(&path);

    assert!(matches!(ensured, Err(Refusal::OthersCanChange)), "{ensured:?}");
}
