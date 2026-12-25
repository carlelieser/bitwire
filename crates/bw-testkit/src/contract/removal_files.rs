//! `StatePort` owed torrent work (A-113): its files read back in order
//! with their paths byte for byte, each file's state is set alone, and
//! the files go with their row.

use std::path::PathBuf;

use bw_core::ids::JobId;
use bw_core::ports::{FileAction, FileState, FileWork, RemovalFile, RemovalWork, StatePort, StateWrite};

use super::state::commit;

pub async fn run(state: &dyn StatePort) {
    let job = JobId::from_parts(70, 70);
    let owed = owed(job);
    commit(state, vec![StateWrite::PutRemovalWork(owed.clone())]).await;
    let read_back = read(state).await;
    assert_eq!(
        read_back,
        std::slice::from_ref(&owed),
        "its files read back in order"
    );

    let trashed = FileState::Trashed(Some("trash-1".to_owned()));
    let sets = vec![
        set(job, 0, trashed.clone()),
        set(job, 1, FileState::Deleted),
        set(JobId::from_parts(71, 71), 0, FileState::Deleted),
    ];
    commit(state, sets).await;
    let FileWork::Torrent { folder, mut files } = owed.work.clone() else {
        unreachable!("a torrent's work")
    };
    files[0].state = trashed;
    files[1].state = FileState::Deleted;
    let expected = FileWork::Torrent { folder, files };
    assert_eq!(
        read(state).await[0].work,
        expected,
        "each file's state is set alone"
    );

    commit(state, vec![StateWrite::DeleteRemovalWork(job)]).await;
    assert_eq!(read(state).await, Vec::new(), "its files go with it");
    commit(state, vec![StateWrite::PutRemovalWork(owed.clone())]).await;
    assert_eq!(read(state).await, [owed], "none is left over to read back");
    commit(state, vec![StateWrite::DeleteRemovalWork(job)]).await;
}

/// Three files of `job`'s torrent, one with a name that is not UTF-8.
fn owed(job: JobId) -> RemovalWork {
    let files = vec![
        file("/d/album/a.bin", FileAction::Trash),
        file("/d/album/b.bin.bwpart", FileAction::Delete),
        RemovalFile {
            path: odd_path(),
            ..file("", FileAction::Trash)
        },
    ];
    RemovalWork {
        job,
        work: FileWork::Torrent {
            folder: PathBuf::from("/d"),
            files,
        },
    }
}

async fn read(state: &dyn StatePort) -> Vec<RemovalWork> {
    let rows = state.removal_work(100).await.expect("read owed work");
    rows.into_iter()
        .filter(|row| row.job == JobId::from_parts(70, 70))
        .collect()
}

fn set(job: JobId, ordinal: u32, state: FileState) -> StateWrite {
    StateWrite::SetRemovalFile { job, ordinal, state }
}

fn file(path: &str, action: FileAction) -> RemovalFile {
    RemovalFile {
        path: PathBuf::from(path),
        action,
        state: FileState::Pending,
    }
}

/// A name the system holds that is not valid UTF-8, where it can be.
fn odd_path() -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(b"/d/album/\xff.bin"))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let units = [0x44, 0x3a, 0x5c, 0xd800, 0x2e];
        PathBuf::from(std::ffi::OsString::from_wide(&units))
    }
}
