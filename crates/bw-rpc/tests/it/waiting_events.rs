//! A job waiting for a retry is told with the failure it waits after, as
//! `lastError` on its `job.state` change and on the job (#680). Time is
//! paused, so the 30 s wait the source asks for passes only once nothing
//! else is left to happen.

use serde_json::{Value, json};

use crate::support::{Peer, QUIETING};

/// The next `job.state` change into `state`.
async fn change_into(peer: &mut Peer, state: &str) -> Value {
    loop {
        let change = peer.notification_named("job.state").await;
        if change["current"] == state {
            return change;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_wait_for_a_retry_is_told_with_its_cause_and_the_job_shows_it() {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let added = peer.ok("job.add", json!({ "inputs": [QUIETING] })).await;
    let id = added["jobs"][0]["id"].clone();

    let waiting = change_into(&mut peer, "waiting").await;
    let job = peer.ok("job.get", json!({ "id": id })).await;

    assert_eq!(waiting["lastError"]["kind"], "http_status", "{waiting}");
    assert!(waiting.get("error").is_none(), "{waiting}");
    assert_eq!(job["lastError"]["kind"], "http_status", "{job}");
    assert_eq!(job["lastError"]["message"], "503 Service Unavailable", "{job}");
    assert!(job.get("error").is_none(), "{job}");
}
