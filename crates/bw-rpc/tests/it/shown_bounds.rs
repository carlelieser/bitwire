//! What `job.get` includes stays within its bound whatever a job holds
//! (ARCHITECTURE §9.2): ranges past `MAX_SHOWN_RANGES` are read in cells,
//! and a connection's host from a link stored before the host bound is cut
//! to an origin's.

use std::sync::Arc;

use bw_core::ids::{JobId, ResourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ResourceRecord, StatePort, StateWrite};
use bw_core::segment::{BLOCK_SIZE, MAX_SHOWN_RANGES, SegmentMap};
use bw_core::text_bounds::MAX_ORIGIN_BYTES;
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use serde_json::{Value, json};

use crate::support::{Peer, Setup, URL};

/// A peer over `state` with a job in a paused queue, so it holds no slot:
/// the peer, the job's id, and the queue's.
async fn held_job(state: &Arc<MemoryState>) -> (Peer, JobId, Value) {
    let setup = Setup {
        state: Arc::clone(state),
        ..Setup::default()
    };
    let mut peer = Peer::ready_in(MemoryStorage::default(), setup).await;
    let held = json!({ "name": "Held", "maxActive": 1 });
    let queue = peer.ok("queue.create", held).await["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    let added = json!({ "inputs": [URL], "options": { "queue": queue } });
    let id = peer.ok("job.add", added).await["ids"][0].clone();
    let id = id.as_str().expect("an id").parse().expect("a job id");
    (peer, id, queue)
}

#[tokio::test(start_paused = true)]
async fn ranges_past_the_bound_a_list_shows_are_read_in_cells() {
    let state = Arc::new(MemoryState::default());
    let (mut peer, job, _) = held_job(&state).await;
    let ranges = u64::try_from(MAX_SHOWN_RANGES).expect("a count") + 1;
    let size = 2 * ranges * BLOCK_SIZE;
    let mut map = SegmentMap::new(size).expect("a map");
    for index in 0..ranges {
        map.mark_complete(2 * index * BLOCK_SIZE..(2 * index + 1) * BLOCK_SIZE);
    }
    let resource = ResourceRecord {
        id: ResourceId::from_parts(1, 7),
        job,
        name: "file.bin".to_owned(),
        size: Some(size),
        validator: None,
    };
    let writes = vec![
        StateWrite::PutResource(resource.clone()),
        StateWrite::PutSegmentMap {
            resource: resource.id,
            map: map.encode(),
        },
    ];
    state.commit(writes).await.expect("stored");

    let got = peer
        .ok(
            "job.get",
            json!({ "id": job.to_string(), "include": ["segments"] }),
        )
        .await;

    let complete = got["segments"]["complete"].as_array().expect("ranges");
    assert!(complete.len() <= MAX_SHOWN_RANGES, "{} ranges", complete.len());
    assert!(got["segments"]["cellBytes"].is_u64(), "{}", got["segments"]);
}

/// The job's connections once it has one: a read each tenth of a second of
/// the paused clock, for a minute of it, so a job that never connects fails
/// the test rather than hanging it.
async fn connections_of(peer: &mut Peer, job: JobId) -> Vec<Value> {
    let asked = json!({ "id": job.to_string(), "include": ["connections"] });
    let mut got = Value::Null;
    for _ in 0..600 {
        got = peer.ok("job.get", asked.clone()).await;
        let open = got["connections"].as_array().filter(|open| !open.is_empty());
        if let Some(open) = open {
            return open.clone();
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("the job opened no connection: {got}");
}

#[tokio::test(start_paused = true)]
async fn a_connections_host_from_a_link_stored_before_the_bound_is_cut_to_an_origins() {
    let state = Arc::new(MemoryState::default());
    let (mut peer, job, queue) = held_job(&state).await;
    let host = format!("{}.example.com", vec!["h".repeat(63); 5].join("."));
    let long = format!("https://{host}/unsized/file.bin");
    peer.serve(&long, b"twelve bytes");
    let mut stored = state.job(job).await.expect("read").expect("the job");
    stored.input = Locator::parse(&long).expect("a URL");
    state
        .commit(vec![StateWrite::put_job(stored)])
        .await
        .expect("stored");
    peer.ok("queue.resume", json!({ "id": queue })).await;

    let open = connections_of(&mut peer, job).await;

    let shown = open[0]["host"].as_str().expect("a host");
    assert_eq!(shown.len(), MAX_ORIGIN_BYTES);
    assert!(host.starts_with(shown), "{shown}");
}
