//! A checked folder writes only in itself (A-160 #489): a link planted at
//! a name is never followed, nothing but the user's own files is removed,
//! and a folder others could change, or one that is missing, is never
//! opened.

use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use bw_private::{CheckedFolder, Refusal};
use tempfile::TempDir;

use super::{mode, usual_umask};

/// A data folder of the user's, owner-only, checked; and a folder
/// elsewhere that planted links point into.
fn planted() -> (TempDir, CheckedFolder, TempDir) {
    let data = tempfile::tempdir().expect("data folder");
    let checked = CheckedFolder::open(data.path()).expect("an owner-only folder passes");
    let elsewhere = tempfile::tempdir().expect("elsewhere");
    (data, checked, elsewhere)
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
    use std::os::unix::fs::PermissionsExt;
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
fn what_a_checked_folder_makes_is_the_owners_alone() {
    let _umask = usual_umask();
    let (data, checked, _elsewhere) = planted();

    let crashes = checked.folder("crashes").expect("a folder made in it");
    let mut file = crashes.create_new("1-1-0.json").expect("a file made in it");
    file.write_all(b"{}").expect("written");

    assert_eq!(mode(&data.path().join("crashes")), 0o700);
    assert_eq!(mode(&data.path().join("crashes/1-1-0.json")), 0o600);
}
