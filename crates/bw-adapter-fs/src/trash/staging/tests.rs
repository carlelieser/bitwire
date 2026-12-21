use std::cell::RefCell;
use std::path::{Path, PathBuf};

use bw_core::ports::{StorageError, StorageErrorKind};

use super::Staging;
use crate::noreplace::MOVERS;

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read")
}

/// A Staging whose folder holds `ours` under `path`'s name, as the Trash
/// leaves it.
fn staged(path: &Path, ours: &str) -> Staging {
    let staging = Staging::beside(path).expect("staging");
    std::fs::write(staging.folder().join("file.bin"), ours).expect("stage");
    staging
}

#[test]
fn a_file_comes_back_to_its_name_and_its_folder_goes() {
    for mover in MOVERS {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("file.bin");
        let staging = staged(&path, "ours");
        let folder = staging.folder().to_owned();

        let settled = staging.settle(&path, mover, |_| panic!("nothing goes back to the Trash"));

        assert_eq!(settled, Ok(()), "{mover:?}");
        assert_eq!(read(&path), "ours");
        assert!(!folder.exists(), "{mover:?} left {folder:?}");
    }
}

#[test]
fn a_file_that_took_the_name_is_never_replaced() {
    for mover in MOVERS {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("file.bin");
        let staging = staged(&path, "ours");
        let folder = staging.folder().to_owned();
        // The name is taken after the Trash gave the file back, before the
        // last step.
        std::fs::write(&path, "theirs").expect("theirs");
        let retrashed = RefCell::new(None::<String>);

        let settled = staging.settle(&path, mover, |staged| {
            retrashed.replace(Some(read(staged)));
            std::fs::remove_file(staged).map_err(|error| crate::io::storage_error("trash", staged, &error))
        });

        assert_eq!(
            settled.map_err(|error| error.kind),
            Err(StorageErrorKind::AlreadyExists)
        );
        assert_eq!(read(&path), "theirs", "{mover:?}");
        assert_eq!(retrashed.into_inner().as_deref(), Some("ours"), "{mover:?}");
        assert!(!folder.exists(), "{mover:?} left {folder:?}");
    }
}

#[test]
fn a_file_the_trash_will_not_take_back_stays_where_the_error_says() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("file.bin");
    let staging = staged(&path, "ours");
    let kept: PathBuf = staging.folder().join("file.bin");
    std::fs::write(&path, "theirs").expect("theirs");

    let settled = staging.settle(&path, MOVERS[0], |staged| {
        Err(StorageError {
            kind: StorageErrorKind::Other,
            operation: "trash",
            path: Some(staged.to_owned()),
            message: "the Trash is full".to_owned(),
        })
    });

    let error = settled.expect_err("not settled");
    assert_eq!(error.path.as_deref(), Some(kept.as_path()));
    assert!(
        error.message.contains(&kept.display().to_string()),
        "{}",
        error.message
    );
    assert_eq!(read(&kept), "ours");
    assert_eq!(read(&path), "theirs");
}

#[test]
fn a_deleted_folder_is_made_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("gone").join("file.bin");
    let staging = staged(&path, "ours");

    let settled = staging.settle(&path, MOVERS[0], |_| panic!("nothing goes back to the Trash"));

    assert_eq!(settled, Ok(()));
    assert_eq!(read(&path), "ours");
}

#[test]
fn a_folder_someone_else_has_by_that_name_is_left_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("file.bin");
    let theirs = dir.path().join(".bitwire-restore");
    std::fs::create_dir(&theirs).expect("theirs");
    std::fs::write(theirs.join("file.bin"), "theirs").expect("theirs");

    let staging = Staging::beside(&path).expect("staging");

    assert_ne!(staging.folder(), theirs.as_path());
    drop(staging);
    assert_eq!(read(&theirs.join("file.bin")), "theirs");
}
