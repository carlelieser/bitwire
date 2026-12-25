//! A path that is not valid Unicode is never stored as a lossy copy, which
//! would name another file (#598): the commit that holds one is refused
//! with a typed error and writes nothing.

use std::path::{Path, PathBuf};

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{FileWork, QueueRecord, RemovalWork, StateErrorKind, StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;

/// The SQL code of the crate holds no lossy conversion of a path.
#[test]
fn no_source_file_converts_a_path_lossily() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut lossy = Vec::new();
    for file in rust_files(&source) {
        let text = std::fs::read_to_string(&file).expect("read a source file");
        for (number, line) in (1..).zip(text.lines()) {
            if line.contains("to_string_lossy") || line.contains(".display()") {
                lossy.push(format!("{}:{number}", file.display()));
            }
        }
    }
    assert!(lossy.is_empty(), "lossy path text at {lossy:?}");
}

fn rust_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).expect("read a source folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

#[cfg(unix)]
mod unix {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    fn unreadable(tail: &[u8]) -> PathBuf {
        Path::new("/dl").join(OsStr::from_bytes(tail))
    }

    fn queue(directory: Option<PathBuf>) -> QueueRecord {
        QueueRecord {
            id: QueueId::from_parts(1, 1),
            name: "Main".into(),
            max_active: 3,
            directory,
            is_paused: false,
            download_limit: None,
            position: 0,
        }
    }

    fn open() -> (tempfile::TempDir, SqliteStore) {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
        (dir, store)
    }

    async fn refused(store: &SqliteStore, writes: Vec<StateWrite>) {
        let error = store.commit(writes).await.expect_err("the commit was written");
        assert_eq!(error.kind, StateErrorKind::PathNotUnicode, "{error}");
        assert!(!error.message.contains('\u{fffd}'), "{}", error.message);
    }

    #[tokio::test]
    async fn a_removal_whose_path_is_not_unicode_is_refused_and_no_row_is_written() {
        let (_dir, store) = open();
        let removal = |job, work| StateWrite::PutRemovalWork(RemovalWork { job, work });
        let writes = vec![
            removal(JobId::from_parts(1, 1), FileWork::Discard("/dl/kept".into())),
            removal(
                JobId::from_parts(1, 2),
                FileWork::Trash(unreadable(b"a\xff/file")),
            ),
        ];

        refused(&store, writes).await;

        assert_eq!(store.removal_work(10).await.expect("read"), Vec::new());
    }

    #[tokio::test]
    async fn a_queue_whose_folder_is_not_unicode_is_refused_and_not_written() {
        let (_dir, store) = open();

        refused(
            &store,
            vec![StateWrite::PutQueue(queue(Some(unreadable(b"a\xff"))))],
        )
        .await;

        assert_eq!(store.queues().await.expect("read"), Vec::new());
    }

    #[tokio::test]
    async fn a_job_whose_folder_is_not_unicode_is_refused_and_not_written() {
        let (_dir, store) = open();
        let queue = queue(None);
        let mut job = crate::support::job(JobId::from_parts(1, 1), queue.id);
        job.directory = Some(unreadable(b"a\xff"));

        refused(
            &store,
            vec![StateWrite::PutQueue(queue), StateWrite::put_job(job)],
        )
        .await;

        assert_eq!(store.queues().await.expect("read"), Vec::new());
    }
}
