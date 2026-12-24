//! The torrent gate (A-89, FEATURES F-2.10): `job.add` refuses a call
//! holding a magnet link or a `.torrent` file as a whole, naming each such
//! input, and adds nothing.

use crate::support::{Peer, URL};
use serde_json::json;

const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const OTHER_MAGNET: &str = "magnet:?xt=urn:btih:c12fe1c06bba254a9dc9f519b335aa7c1367a88a";

#[tokio::test(start_paused = true)]
async fn a_call_with_torrent_inputs_is_refused_naming_every_one() {
    let mut peer = Peer::ready().await;
    let params = json!({ "inputs": [MAGNET, URL, { "input": "/data/Album.TORRENT" }, OTHER_MAGNET] });

    let error = peer.call("job.add", params).await.error.expect("refused");

    let data = json!({ "kind": "invalid_input", "detail": "torrents_unavailable", "inputs": [0, 2, 3] });
    assert_eq!(error.code, 1104);
    assert_eq!(error.data, data);
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_call_without_torrent_inputs_adds_as_before() {
    let mut peer = Peer::ready().await;

    let added = peer.ok("job.add", json!({ "inputs": [URL] })).await;

    assert_eq!(added["jobs"].as_array().map(Vec::len), Some(1));
}
