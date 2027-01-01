use crate::support::{Peer, URL};
use serde_json::json;

#[tokio::test(start_paused = true)]
async fn job_input_returns_the_stored_link() {
    let mut peer = Peer::ready().await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["ids"][0].clone();

    let got = peer.ok("job.input", json!({ "id": id })).await;

    assert_eq!(got["input"], URL);
}
