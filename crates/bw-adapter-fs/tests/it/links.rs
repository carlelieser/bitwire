//! A link at a job's name holds it as a file does, wherever it points, so
//! no policy mistakes the name for free before fetching, and no link below
//! a job's folder is followed to read a finished file; a hard link is the
//! file and is read, and a FIFO is never waited on.

#![cfg(unix)]

use bw_adapter_fs::FsStorage;
use bw_core::path::TargetPath;
use bw_core::ports::{StorageErrorKind, StoragePort};
use rustix::fs::{Mode, OFlags};

const NOT_FOUND: StorageErrorKind = StorageErrorKind::NotFound;

#[tokio::test]
async fn a_link_that_points_nowhere_holds_its_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("file.bin")).expect("absolute");
    std::os::unix::fs::symlink(dir.path().join("gone.bin"), target.as_path()).expect("link");

    let is_taken = FsStorage::new().exists(&target).await.expect("exists");

    assert!(is_taken);
}

/// A seeding torrent reads only what it put in the job's folder: a link
/// planted at a file's name, to a file or a folder outside, is not read.
#[tokio::test]
async fn a_finished_file_behind_a_link_is_not_opened() {
    let dir = tempfile::tempdir().expect("temp dir");
    let outside = tempfile::tempdir().expect("outside dir");
    let secret = outside.path().join("secret.txt");
    std::fs::write(&secret, b"private").expect("write");
    let storage = FsStorage::new();
    for pointed in [secret, outside.path().to_owned()] {
        let link = dir.path().join("seeded.bin");
        std::os::unix::fs::symlink(&pointed, &link).expect("link");

        let opened = storage.open_finished(dir.path(), "seeded.bin").await;

        assert_eq!(opened.map(drop).map_err(|error| error.kind), Err(NOT_FOUND));
        std::fs::remove_file(&link).expect("remove link");
    }
}

/// A link in a folder above the file is not followed either, wherever it
/// points, and is refused as a link on every system, while the job's
/// folder itself may be reached through one.
#[tokio::test]
async fn a_finished_file_below_a_linked_folder_is_not_opened() {
    let dir = tempfile::tempdir().expect("temp dir");
    let outside = tempfile::tempdir().expect("outside dir");
    std::fs::write(outside.path().join("secret.txt"), b"private").expect("write");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("disc")).expect("link");
    let storage = FsStorage::new();

    let below = storage.open_finished(dir.path(), "disc/secret.txt").await;
    let linked_folder = storage
        .open_finished(&dir.path().join("disc"), "secret.txt")
        .await;

    let refusal = below.map(drop).map_err(|error| (error.kind, error.message));
    assert_eq!(refusal, Err((NOT_FOUND, "a link is not followed".to_owned())));
    assert_eq!(linked_folder.map(|opened| opened.size), Ok(7));
}

/// A hard link is the file itself, as tools that link finished downloads
/// into a library make them, so it is read.
#[tokio::test]
async fn a_hard_linked_finished_file_is_opened() {
    let dir = tempfile::tempdir().expect("temp dir");
    let library = dir.path().join("library.bin");
    std::fs::write(&library, b"shared").expect("write");
    std::fs::hard_link(&library, dir.path().join("seeded.bin")).expect("hard link");

    let opened = FsStorage::new().open_finished(dir.path(), "seeded.bin").await;

    assert_eq!(opened.map(|opened| opened.size), Ok(6));
}

/// A FIFO at a file's name is refused without opening it: the writer the
/// test starts stays blocked until the test itself opens the reading end,
/// so an open that waited for a writer would succeed and fail the test.
#[tokio::test]
async fn a_fifo_at_a_finished_name_is_refused_without_waiting() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fifo = dir.path().join("seeded.bin");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo");
    assert!(made.success(), "mkfifo failed");
    let writing = fifo.clone();
    let writer = std::thread::spawn(move || std::fs::OpenOptions::new().write(true).open(writing).map(drop));

    let opened = FsStorage::new().open_finished(dir.path(), "seeded.bin").await;

    assert_eq!(opened.map(drop).map_err(|error| error.kind), Err(NOT_FOUND));
    let reader = rustix::fs::open(&fifo, OFlags::RDONLY | OFlags::NONBLOCK, Mode::empty()).expect("reader");
    writer.join().expect("writer").expect("the writer opened");
    drop(reader);
}
