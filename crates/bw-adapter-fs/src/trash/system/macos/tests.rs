//! Giving files back from a Trash these tests make themselves, laid out as
//! an external volume's `.Trashes`, so none touches the person's Trash.

use std::path::{Path, PathBuf};

use bw_core::ports::StorageErrorKind;

use super::give_back;
use crate::noreplace::Mover;
use crate::trash::handle;

struct Volume {
    _root: tempfile::TempDir,
    held: PathBuf,
    path: PathBuf,
}

/// A file in a volume's Trash, and the name it had, whose folder is gone.
fn trashed() -> (Volume, String) {
    let root = tempfile::tempdir().expect("temp dir");
    let trash = root.path().join(".Trashes").join("501");
    std::fs::create_dir_all(&trash).expect("trash");
    let held = trash.join("file.bin");
    std::fs::write(&held, "ours").expect("held");
    let identity = handle::identity(&held).expect("identity");
    let trashed = handle::join(&identity, held.to_str().expect("text"));
    let path = root.path().join("Downloads").join("file.bin");
    (
        Volume {
            _root: root,
            held,
            path,
        },
        trashed,
    )
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read")
}

#[test]
fn a_file_comes_back_from_its_volume_s_trash_into_a_folder_made_again() {
    let (volume, trashed) = trashed();

    give_back(&trashed, &volume.path, Mover::Native).expect("restore");

    assert_eq!(read(&volume.path), "ours");
    assert!(!volume.held.exists());
}

#[test]
fn a_file_stays_in_the_trash_rather_than_replace_one_that_took_its_name() {
    let (volume, trashed) = trashed();
    std::fs::create_dir_all(volume.path.parent().expect("folder")).expect("folder");
    std::fs::write(&volume.path, "theirs").expect("theirs");

    let restored = give_back(&trashed, &volume.path, Mover::Native);

    assert_eq!(
        restored.map_err(|error| error.kind),
        Err(StorageErrorKind::AlreadyExists)
    );
    assert_eq!(read(&volume.path), "theirs");
    assert_eq!(read(&volume.held), "ours");
}

#[test]
fn an_emptied_trash_gives_nothing_back() {
    let (volume, trashed) = trashed();
    std::fs::remove_file(&volume.held).expect("empty");

    let restored = give_back(&trashed, &volume.path, Mover::Native);

    assert_eq!(
        restored.map_err(|error| error.kind),
        Err(StorageErrorKind::NotFound)
    );
    // Its deleted folder is not made again for nothing.
    assert!(!volume.path.parent().expect("folder").exists());
}

#[test]
fn a_later_file_the_trash_holds_by_that_name_is_not_taken_for_it() {
    let (volume, trashed) = trashed();
    std::fs::remove_file(&volume.held).expect("empty");
    std::fs::write(&volume.held, "later").expect("later");

    let restored = give_back(&trashed, &volume.path, Mover::Native);

    assert_eq!(
        restored.map_err(|error| error.kind),
        Err(StorageErrorKind::NotFound)
    );
    assert_eq!(read(&volume.held), "later");
    assert!(!volume.path.exists());
}
