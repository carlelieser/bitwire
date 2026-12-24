//! A folder inside a torrent job's folder (A-81, P-24 point 1): `job.add`
//! refuses it as the call's `directory`, where the params give it, and
//! names the torrent by `jobId`.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use serde_json::{Value, json};

use crate::support::{Peer, URL};

const ARCHIVE: &str = "https://example.com/files/a.zip";
const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const TORRENT: &str = "01BX5ZZKBKACTAV9WEVGEMMVR1";

/// Puts a finished torrent job whose folder is `name` in the default
/// folder in the store; a finished torrent holds its folder as it seeds.
async fn torrent_named(peer: &Peer, name: &str) -> JobId {
    let queue = peer.state.queues().await.expect("queues")[0].id;
    let id = TORRENT.parse::<JobId>().expect("a job id");
    let input = Locator::parse(MAGNET).expect("a magnet link");
    let record = JobRecord {
        name: name.to_owned(),
        state: State::Complete,
        ..JobRecord::queued(id, queue, input)
    };
    peer.state
        .commit(vec![StateWrite::put_job(record)])
        .await
        .expect("seed");
    id
}

fn refusal(path: &str, torrent: JobId) -> Value {
    json!({ "kind": "invalid_input", "field": "directory", "path": path, "jobId": torrent.to_string() })
}

#[tokio::test(start_paused = true)]
async fn the_calls_folder_inside_a_torrents_folder_is_refused_as_the_options_directory() {
    let mut peer = Peer::ready().await;
    let torrent = torrent_named(&peer, "album").await;
    let inside = crate::support::folder().join("album").display().to_string();

    let params = json!({ "inputs": [URL], "options": { "directory": inside } });
    let error = peer.call("job.add", params).await.error.expect("refused");

    assert_eq!(error.data, refusal("options.directory", torrent));
}

#[tokio::test(start_paused = true)]
async fn a_rows_category_folder_inside_a_torrents_folder_is_refused_at_that_row() {
    let mut peer = Peer::ready().await;
    let torrent = torrent_named(&peer, "Archives").await;
    peer.ok("settings.patch", json!({ "storage.sort_by_category": true }))
        .await;

    let params = json!({ "inputs": [URL, ARCHIVE] });
    let error = peer.call("job.add", params).await.error.expect("refused");

    assert_eq!(error.data, refusal("inputs[1].directory", torrent));
}
