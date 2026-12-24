//! Torrents removed with their files journaled (A-113), and the start
//! after: what the journal tests share.

use std::path::PathBuf;

use bw_app::{Data, Removal, TorrentSource};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{
    FileAction, FileState, FileWork, MAX_STARTUP_WORK, RemovalFile, RemovalWork, StatePort, StateWrite,
    StorageErrorKind,
};
use bw_testkit::fakes::Script;
use bw_testkit::torrent::{TorrentBuilder, Version};

use super::Setup;
use super::swarm::{SwarmFixture, placed};

pub const TRASH: Removal = Removal {
    data: Data::Delete,
    expect: None,
};

/// `count` files at the top of `album`, `f1.bin` on.
pub fn flat(count: usize) -> Vec<Vec<String>> {
    (1..=count).map(|n| vec![format!("f{n}.bin")]).collect()
}

pub fn file(n: usize) -> PathBuf {
    placed(&format!("album/f{n}.bin"))
}

/// A finished torrent `album` of the files at `paths` below it.
pub async fn finished(fixture: &SwarmFixture, paths: &[Vec<String>]) -> (JobId, Vec<Vec<u8>>) {
    let contents: Vec<Vec<u8>> = (0..paths.len())
        .map(|seed| {
            (0..5_000_u32)
                .map(|index| (index % 251) as u8 ^ seed as u8)
                .collect()
        })
        .collect();
    let mut builder = TorrentBuilder::new("album", Version::V1);
    for (path, bytes) in paths.iter().zip(&contents) {
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        builder = builder.file(&names, bytes.clone());
    }
    let seeded = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(TorrentSource::File(seeded)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;
    (job.id, contents)
}

/// A second engine on the first one's store and disk, as after a crash.
pub async fn start_again(fixture: &SwarmFixture) -> SwarmFixture {
    let setup = Setup {
        state: std::sync::Arc::clone(&fixture.state),
        storage: std::sync::Arc::clone(&fixture.storage),
        ..Setup::default()
    };
    SwarmFixture::start_with(setup, Some(std::sync::Arc::clone(&fixture.swarm))).await
}

pub async fn owed(state: &dyn StatePort) -> Vec<RemovalWork> {
    state
        .removal_work(MAX_STARTUP_WORK)
        .await
        .expect("read owed work")
}

pub fn files_of(row: &RemovalWork) -> Vec<RemovalFile> {
    match &row.work {
        FileWork::Torrent { files, .. } => files.clone(),
        other => panic!("not a torrent's work: {other:?}"),
    }
}

/// Owes the files at `files` beneath the default folder for a job no
/// longer listed.
pub async fn owe(fixture: &SwarmFixture, files: Vec<(PathBuf, FileAction)>) {
    let files = files.into_iter().map(|(path, action)| RemovalFile {
        path,
        action,
        state: FileState::Pending,
    });
    let row = RemovalWork {
        job: JobId::from_parts(90, 90),
        work: FileWork::Torrent {
            folder: placed(""),
            files: files.collect(),
        },
    };
    let seeded = fixture.state.commit(vec![StateWrite::PutRemovalWork(row)]).await;
    seeded.expect("seed");
}

pub fn folder_ops(fixture: &SwarmFixture) -> Vec<(PathBuf, Result<(), StorageErrorKind>)> {
    let ops = fixture.storage.ops().into_iter();
    let folders = ops.filter(|op| op.operation == "remove_dir_if_empty");
    folders.map(|op| (op.path, op.outcome)).collect()
}
