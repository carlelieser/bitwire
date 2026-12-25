//! A checked folder writes only in itself (A-160 #489): a link planted at
//! a name is never followed, nothing but the user's own files is removed,
//! and a folder others could change, or one that is missing, is never
//! opened.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use bw_private::test_support::report_owner;
use bw_private::{CheckedFolder, Refusal};
use tempfile::TempDir;

use super::{mode, usual_umask};

/// A data folder of the user's, owner-only, checked; and a folder
/// elsewhere that planted links point into.
/// The uid of `nobody`, another user on every Unix.
const NOBODY: u32 = 65_534;

fn planted() -> (TempDir, CheckedFolder, TempDir) {
    let data = owner_only();
    let checked = CheckedFolder::open(data.path()).expect("an owner-only folder passes");
    let elsewhere = tempfile::tempdir().expect("elsewhere");
    (data, checked, elsewhere)
}

/// A folder as the engine's start leaves the data folder: owner-only, so
/// a client writes in it (#553).
fn owner_only() -> TempDir {
    let mut builder = tempfile::Builder::new();
    builder.permissions(fs::Permissions::from_mode(0o700));
    builder.tempdir().expect("data folder")
}

fn text_of(path: &Path) -> String {
    fs::read_to_string(path).expect("the file reads")
}

fn theirs(elsewhere: &TempDir) -> PathBuf {
    let target = elsewhere.path().join("theirs");
    fs::write(&target, "kept").expect("a file elsewhere");
    target
}

#[test]
fn a_file_is_never_made_through_a_link_planted_at_its_name() {
    let (data, checked, elsewhere) = planted();
    let target = elsewhere.path().join("made");
    symlink(&target, data.path().join("report.json")).expect("a dangling link");

    let made = checked.create_new("report.json");

    assert!(made.is_err(), "{made:?}");
    assert!(!target.exists(), "made through the link");
}

#[test]
fn a_file_is_never_opened_or_made_through_a_link_planted_at_its_name() {
    let (data, checked, elsewhere) = planted();
    let target = theirs(&elsewhere);
    let dangling = elsewhere.path().join("made");
    symlink(&target, data.path().join("run.lock")).expect("a link");
    symlink(&dangling, data.path().join("other.lock")).expect("a dangling link");

    let opened = checked.open_file("run.lock");
    let held = checked.open_or_create("run.lock");
    let made = checked.open_or_create("other.lock");

    assert!(opened.is_err() && held.is_err() && made.is_err());
    assert_eq!(text_of(&target), "kept");
    assert!(!dangling.exists(), "made through the link");
}

/// Refused as the user's own file is refused when it is not, by the
/// file's path in full (P-73), not by the system's word for a link.
#[test]
fn a_link_at_a_files_name_is_refused_as_not_the_users_own_naming_it() {
    let (data, checked, elsewhere) = planted();
    let target = theirs(&elsewhere);
    symlink(&target, data.path().join("1-1-0.json")).expect("a link");

    let opened = checked.open_file("1-1-0.json");

    let error = opened.expect_err("a link is refused");
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied, "{error}");
    let named = data.path().join("1-1-0.json").display().to_string();
    assert!(error.to_string().contains(&named), "{error}");
}

#[test]
fn only_the_users_own_files_are_removed() {
    let (data, checked, elsewhere) = planted();
    let target = theirs(&elsewhere);
    symlink(&target, data.path().join("1-1-0.json")).expect("a link");
    fs::create_dir(data.path().join("2-1-0.json")).expect("a folder");

    let link = checked.remove_file("1-1-0.json");
    let folder = checked.remove_file("2-1-0.json");

    assert!(link.is_err() && folder.is_err(), "{link:?} {folder:?}");
    assert!(
        fs::symlink_metadata(data.path().join("1-1-0.json")).is_ok(),
        "the link is left"
    );
    assert!(data.path().join("2-1-0.json").is_dir(), "the folder is left");
    assert_eq!(text_of(&target), "kept");
}

#[test]
fn a_folder_is_never_made_or_opened_through_a_link() {
    let (data, checked, elsewhere) = planted();
    let dangling = elsewhere.path().join("made");
    symlink(elsewhere.path(), data.path().join("crashes")).expect("a link");
    symlink(&dangling, data.path().join("updates")).expect("a dangling link");

    let linked = checked
        .folder("crashes")
        .and_then(|crashes| crashes.create_new("x"));
    let made = checked.folder("updates");

    assert!(linked.is_err() && made.is_err());
    assert_eq!(fs::read_dir(elsewhere.path()).expect("elsewhere").count(), 0);
}

#[test]
fn a_folder_others_can_write_in_is_never_opened() {
    let data = tempfile::tempdir().expect("data folder");
    fs::set_permissions(data.path(), fs::Permissions::from_mode(0o777)).expect("open it");

    let opened = CheckedFolder::open(data.path());

    assert!(
        matches!(opened, Err(Refusal::OthersCanChange)),
        "{:?}",
        opened.err()
    );
}

#[test]
fn a_missing_folder_is_never_opened_or_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let gone = dir.path().join("data");

    let opened = CheckedFolder::open(&gone);

    assert!(opened.is_err());
    assert!(!gone.exists(), "the check made the folder");
}

#[test]
fn a_name_that_leaves_the_folder_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    fs::create_dir(&data).expect("data folder");
    let checked = CheckedFolder::open(&data).expect("an owner-only folder passes");

    let up = checked.create_new("../escaped");
    let down = checked.folder("a/b");

    assert!(up.is_err() && down.is_err());
    assert!(!dir.path().join("escaped").exists(), "written above the folder");
}

#[test]
fn a_folder_in_it_others_may_write_in_is_refused_by_its_path_in_full() {
    let (data, checked, _elsewhere) = planted();
    let crashes = data.path().join("crashes");
    fs::create_dir(&crashes).expect("a folder");
    fs::set_permissions(&crashes, fs::Permissions::from_mode(0o777)).expect("open it");

    let opened = checked.folder("crashes");

    let error = opened.expect_err("refused");
    assert!(
        error.to_string().contains(&crashes.display().to_string()),
        "{error}"
    );
}

/// The mode given to `mkdirat` passes through the umask; one that takes
/// the owner's write bit is given back.
#[test]
fn a_folder_made_in_it_is_the_owners_whatever_the_umask() {
    let umask = usual_umask();
    let (data, checked, _elsewhere) = planted();
    umask.set(0o277);

    let made = checked.folder("crashes").map(drop);

    assert!(made.is_ok(), "{made:?}");
    assert_eq!(mode(&data.path().join("crashes")), 0o700);
}

#[test]
fn a_folder_in_it_is_opened_but_never_made_and_removed_only_when_the_users() {
    let (data, checked, elsewhere) = planted();
    fs::create_dir(data.path().join("updates")).expect("a folder");
    symlink(elsewhere.path(), data.path().join("linked")).expect("a link");

    let missing = checked.open_folder("gone").map(drop);
    let opened = checked.open_folder("updates").map(drop);
    let link = checked.remove_dir("linked");
    let removed = checked.remove_dir("updates");

    assert!(missing.is_err() && !data.path().join("gone").exists());
    assert!(opened.is_ok() && link.is_err(), "{opened:?} {link:?}");
    assert!(removed.is_ok() && !data.path().join("updates").exists());
    assert!(elsewhere.path().is_dir(), "removed through the link");
}

/// A pipe at a name is never opened to wait on: it is refused at once.
#[test]
fn a_pipe_at_a_name_is_refused_without_waiting_on_it() {
    let (data, checked, _elsewhere) = planted();
    let pipe = data.path().join("release.json");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo runs").success(), "a pipe made");

    let read = checked.read("release.json");

    assert!(read.is_err(), "{read:?}");
}

/// Only root can give a file in the folder to another user, so this runs
/// with `--ignored` as root, on QA's guest; without root,
/// `a_file_reported_as_another_users_is_neither_read_nor_removed` holds the
/// rule through the reported owner.
#[test]
#[ignore = "root: QA guest"]
fn another_users_file_is_refused_and_not_read_as_root() {
    let (data, checked, _elsewhere) = planted();
    let file = data.path().join("release.json");
    fs::write(&file, "theirs").expect("a file");
    std::os::unix::fs::chown(&file, Some(65_534), Some(65_534)).expect("give it to nobody");

    let read = checked.read("release.json");

    assert!(read.is_err(), "{read:?}");
}

/// The owners as reported in place of the system's, as root's `chown`
/// would make them (#553).
#[test]
fn a_file_reported_as_another_users_is_neither_read_nor_removed() {
    let (data, checked, _elsewhere) = planted();
    let file = data.path().join("release.json");
    fs::write(&file, "theirs").expect("a file");
    report_owner(&file, NOBODY);

    let read = checked.read("release.json");
    let removed = checked.remove_file("release.json");

    assert!(read.is_err() && removed.is_err(), "{read:?} {removed:?}");
    assert_eq!(text_of(&file), "theirs");
}

#[test]
fn a_folder_in_it_reported_as_another_users_is_neither_opened_nor_removed() {
    let (data, checked, _elsewhere) = planted();
    let updates = data.path().join("updates");
    fs::create_dir(&updates).expect("a folder");
    report_owner(&updates, NOBODY);

    let opened = checked.open_folder("updates").map(drop);
    let removed = checked.remove_dir("updates");

    assert!(opened.is_err() && removed.is_err(), "{opened:?} {removed:?}");
    assert!(updates.is_dir());
}

#[test]
fn what_a_checked_folder_makes_is_the_owners_alone() {
    let _umask = usual_umask();
    let (data, checked, _elsewhere) = planted();

    let crashes = checked.folder("crashes").expect("a folder made in it");
    let mut file = crashes.create_new("1-1-0.json").expect("a file made in it");
    file.write_all(b"{}").expect("written");

    assert_eq!(mode(&data.path().join("crashes")), 0o700);
    assert_eq!(mode(&data.path().join("crashes/1-1-0.json")), 0o600);
}
