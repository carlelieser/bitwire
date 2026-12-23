//! Undo brings back what a torrent job keeps beside its row: removing the
//! job deletes its torrent and progress with it, and Undo puts both back.

use std::sync::Arc;
use std::time::Duration;

use crate::support::{Fixture, GatedProtocol, Setup, URL, settings};
use bw_app::{AddJob, Data, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::torrent::{FilePriority, PieceSet, StoredMetainfo, TorrentProgress, TorrentRecord};

fn torrent() -> TorrentRecord {
    TorrentRecord {
        metainfo: Some(StoredMetainfo::Torrent(Arc::new(b"d4:infod4:name1:aee".to_vec()))),
        magnet: Some("magnet:?xt=urn:btih:c9e15763f722f23e98a29decdfae341b98d53056".to_owned()),
        placed: vec!["a".to_owned()],
        priorities: vec![FilePriority::High],
    }
}

fn progress() -> TorrentProgress {
    let mut have = PieceSet::empty(3);
    have.insert(1);
    TorrentProgress {
        have,
        uploaded: 7,
        downloaded: 9,
        seeded_for: Duration::from_secs(5),
    }
}

fn stored(job: JobId) -> Vec<StateWrite> {
    vec![
        StateWrite::PutTorrent {
            job,
            torrent: Box::new(torrent()),
        },
        StateWrite::PutTorrentProgress {
            job,
            progress: Box::new(progress()),
        },
    ]
}

#[tokio::test(start_paused = true)]
async fn undo_restores_a_removed_jobs_torrent_and_progress() {
    let setup = Setup {
        settings: Settings {
            undo_window: Duration::from_secs(60),
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    fixture.state.commit(stored(id)).await.expect("store the torrent");
    let engine = &fixture.engine;

    let removed = engine.remove(id, Data::KeepFinished).await.expect("remove");
    let removal = engine
        .keep_for_undo(vec![removed.expect("can be undone")])
        .expect("kept");
    assert_eq!(fixture.state.torrent(id).await.expect("read"), None);
    engine.restore(removal).await.expect("restore");

    assert_eq!(fixture.state.torrent(id).await.expect("read"), Some(torrent()));
    assert_eq!(
        fixture.state.torrent_progress(id).await.expect("read"),
        Some(progress())
    );
}
