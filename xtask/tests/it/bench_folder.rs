//! The folder a bench run owns: unique, private, refused if taken, and
//! gone when the run ends however it ends.

use std::os::unix::fs::PermissionsExt;

use xtask::measure::folder::{RunFolder, refuse_for_p9};

#[test]
fn each_run_gets_its_own_private_folder() {
    let parent = tempfile::tempdir().expect("temp dir");

    let first = RunFolder::create(parent.path()).expect("first folder");
    let second = RunFolder::create(parent.path()).expect("second folder");

    assert_ne!(first.path(), second.path());
    assert_eq!(first.path().parent(), Some(parent.path()));
    let mode = std::fs::metadata(first.path())
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(
        first.path().as_os_str().len() < 80,
        "a socket under it must fit the Unix limit: {}",
        first.path().display()
    );
}

#[test]
fn a_folder_that_exists_is_refused_and_left_alone() {
    let parent = tempfile::tempdir().expect("temp dir");
    let taken = parent.path().join("taken");
    std::fs::create_dir(&taken).expect("create it");
    std::fs::write(taken.join("keep"), "mine").expect("write a file");

    let refused = RunFolder::at(taken.clone()).expect_err("refused");
    drop(refused);

    assert!(taken.join("keep").exists());
}

#[test]
fn the_folder_is_removed_with_its_contents_when_the_run_drops_it() {
    let parent = tempfile::tempdir().expect("temp dir");
    let folder = RunFolder::create(parent.path()).expect("folder");
    let path = folder.path().to_path_buf();
    std::fs::create_dir_all(path.join("data")).expect("a subfolder");
    std::fs::write(path.join("data/file"), "bytes").expect("a file");

    // The path a failed run leaves by: it returns early and drops the guard.
    let failing = |folder: RunFolder| -> Result<(), String> {
        let _held = folder;
        Err("the run failed".into())
    };
    failing(folder).expect_err("the run fails");

    assert!(!path.exists());
}

#[test]
fn closing_the_folder_removes_it() {
    let parent = tempfile::tempdir().expect("temp dir");
    let folder = RunFolder::create(parent.path()).expect("folder");
    let path = folder.path().to_path_buf();

    folder.close().expect("removed");

    assert!(!path.exists());
}

#[test]
fn p9_is_refused_on_a_filesystem_that_is_memory() {
    let refused = refuse_for_p9("tmpfs").expect_err("tmpfs is refused");

    assert!(refused.contains("tmpfs"), "{refused}");
    assert!(refused.contains("TMPDIR"), "{refused}");
    assert!(refuse_for_p9("ramfs").is_err());
    assert!(refuse_for_p9("apfs").is_ok());
    assert!(refuse_for_p9("ext4").is_ok());
}
