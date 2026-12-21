mod support;

use bw_core::api::ErrorKind;
use bw_core::ports::VerifyPort;
use bw_testkit::fakes::{FNV1A_64, FnvVerifier};
use serde_json::{Value, json};
use support::{BAD, HANGING, Peer, SLOW, URL};

const BODY: &[u8] = b"twelve bytes";
const OTHER: &str = "https://example.com/other.bin";
/// Well formed, but no verifier in the test engine computes SHA-256.
const SHA256: &str = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

async fn fnv(bytes: &[u8]) -> String {
    let mut hasher = FnvVerifier::default().hasher(&FNV1A_64).await.expect("fnv");
    hasher.update(bytes);
    hasher.finish().to_hex()
}

/// Adds `entry` and waits, on a subscription opened here, for it to settle.
async fn settled(peer: &mut Peer, entry: Value, state: &str) -> Value {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let added = peer.ok("job.add", json!({ "inputs": [entry] })).await;
    let id = added["jobs"][0]["id"].clone();
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == state {
            return event["job"].clone();
        }
    }
}

fn kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

#[tokio::test(start_paused = true)]
async fn an_entry_names_its_file_and_is_verified_against_its_checksum() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let checksum = format!("fnv1a64:{}", fnv(BODY).await);

    let entry = json!({ "input": URL, "name": "chosen.bin", "checksum": checksum });
    let job = settled(&mut peer, entry, "complete").await;

    assert_eq!(job["name"], "chosen.bin");
    let [verified] = job["checksums"].as_array().expect("checksums").as_slice() else {
        panic!("one checksum: {job}");
    };
    assert_eq!(verified["algorithm"], "fnv1a64");
    assert_eq!(verified["origin"], "user");
    assert_eq!(verified["status"], "verified");
    assert_eq!(verified["actual"], verified["expected"]);
    assert!(verified["verifiedAt"].is_i64(), "no time: {verified}");
}

#[tokio::test(start_paused = true)]
async fn a_published_checksum_is_kept_as_the_sidecar_files() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let digest = fnv(BODY).await;

    let entry = json!({ "input": URL, "checksum": format!("fnv1a64:{digest}"), "publishedChecksum": format!("fnv1a64:{digest}") });
    let job = settled(&mut peer, entry, "complete").await;

    let origins: Vec<&Value> = job["checksums"]
        .as_array()
        .expect("checksums")
        .iter()
        .map(|checksum| &checksum["origin"])
        .collect();
    assert_eq!(origins, [&json!("user"), &json!("sidecar")]);
    assert_eq!(job["checksums"][1]["status"], "verified");
}

#[tokio::test(start_paused = true)]
async fn a_published_checksum_that_is_not_one_is_refused() {
    let mut peer = Peer::ready().await;

    let entry = json!({ "input": URL, "publishedChecksum": "abc" });
    let response = peer.call("job.add", json!({ "inputs": [entry] })).await;

    assert_eq!(kind(&response), Some(ErrorKind::InvalidInput), "{response:?}");
}

#[tokio::test(start_paused = true)]
async fn a_file_that_differs_from_its_checksum_fails_and_shows_its_digest() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);

    let entry = json!({ "input": URL, "checksum": "fnv1a64:0000000000000000" });
    let job = settled(&mut peer, entry, "failed").await;

    assert_eq!(job["error"]["kind"], "checksum_mismatch");
    assert_eq!(job["checksums"][0]["status"], "mismatch");
    assert_eq!(job["checksums"][0]["actual"], fnv(BODY).await);
}

#[tokio::test(start_paused = true)]
async fn a_checksum_no_verifier_computes_is_shown_and_not_enforced() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);

    let job = settled(&mut peer, json!({ "input": URL, "checksum": SHA256 }), "complete").await;

    let unsupported = &job["checksums"][0];
    assert_eq!(unsupported["status"], "unsupported");
    assert_eq!(unsupported["algorithm"], "sha256");
    assert_eq!(unsupported["isWeak"], false);
}

#[tokio::test(start_paused = true)]
async fn an_unrecognized_checksum_adds_no_jobs() {
    let mut peer = Peer::ready().await;

    let refused = peer
        .call(
            "job.add",
            json!({ "inputs": [OTHER, { "input": URL, "checksum": "abc" }] }),
        )
        .await;
    let listed = peer.ok("job.list", json!({})).await;

    assert_eq!(kind(&refused), Some(ErrorKind::InvalidInput));
    let error = refused.error.expect("error");
    assert_eq!(error.message, r#""abc" is not a recognized checksum"#);
    assert_eq!(error.data, json!({ "kind": "invalid_input" }));
    assert_eq!(listed["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn an_update_replaces_and_removes_the_users_checksum() {
    let mut peer = Peer::ready().await;
    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": [{ "input": HANGING, "checksum": format!("md5:{}", "0".repeat(32)) }] }),
        )
        .await;
    let id = added["jobs"][0]["id"].clone();

    let replaced = peer
        .ok("job.update", json!({ "id": id, "checksum": SHA256 }))
        .await;
    let removed = peer.ok("job.update", json!({ "id": id, "checksum": null })).await;
    let refused = peer
        .call("job.update", json!({ "id": id, "checksum": "sha256:xyz" }))
        .await;

    let checksums = replaced["checksums"].as_array().expect("checksums");
    let algorithms: Vec<&Value> = checksums.iter().map(|checksum| &checksum["algorithm"]).collect();
    assert_eq!(algorithms, [&json!("sha256")]);
    assert_eq!(removed.get("checksums"), None);
    assert_eq!(kind(&refused), Some(ErrorKind::InvalidInput));
    let error = refused.error.expect("error");
    assert_eq!(error.message, r#""sha256:xyz" is not a recognized checksum"#);
    assert_eq!(error.data, json!({ "kind": "invalid_input" }));
}

#[tokio::test(start_paused = true)]
async fn md5_and_sha1_are_marked_weak() {
    let mut peer = Peer::ready().await;
    let inputs = json!([
        { "input": HANGING, "checksum": "0".repeat(32) },
        { "input": OTHER, "checksum": "0".repeat(40) },
    ]);

    let added = peer.ok("job.add", json!({ "inputs": inputs })).await;

    let weak: Vec<&Value> = added["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| &job["checksums"][0]["isWeak"])
        .collect();
    assert_eq!(weak, [&json!(true), &json!(true)]);
}

async fn discovering() -> Peer {
    let mut peer = Peer::ready().await;
    peer.ok("settings.patch", json!({ "checksum.sidecar_discovery": true }))
        .await;
    peer
}

#[tokio::test(start_paused = true)]
async fn a_probe_offers_the_checksum_published_next_to_the_file() {
    let mut peer = discovering().await;
    peer.serve(URL, BODY);
    let hex = "ab".repeat(32);
    peer.serve(&format!("{URL}.sha256"), format!("{hex}  file.bin\n").as_bytes());

    let probe = peer.ok("job.probe", json!({ "input": URL })).await;

    let published = &probe["publishedChecksum"];
    assert_eq!(published["checksum"], format!("sha256:{hex}"));
    assert_eq!(published["url"], format!("{URL}.sha256"));
}

#[tokio::test(start_paused = true)]
async fn a_probe_replies_by_the_deadline_while_a_sidecar_never_answers() {
    let mut peer = discovering().await;
    peer.serve(SLOW, BODY);
    let started = tokio::time::Instant::now();

    let patience = bw_app::SIDECAR_DEADLINE + std::time::Duration::from_secs(1);
    let reply = tokio::time::timeout(patience, peer.ok("job.probe", json!({ "input": SLOW })));
    let probe = reply.await.expect("the probe waited past the deadline");

    assert_eq!(probe["size"], BODY.len());
    assert!(probe.get("publishedChecksum").is_none(), "{probe}");
    assert_eq!(started.elapsed(), bw_app::SIDECAR_DEADLINE);
}

/// Every fetch of the file sends other bytes, none matching the server's
/// digest: the job fails, and shows the failed range and its digest.
#[tokio::test(start_paused = true)]
async fn a_range_that_fails_its_content_digest_twice_shows_its_blocks_and_digest() {
    let mut peer = Peer::ready().await;
    peer.serve(BAD, BODY);

    let failed = settled(&mut peer, json!({ "input": BAD }), "failed").await;
    let id = failed["id"].clone();
    let job = peer
        .ok("job.get", json!({ "id": id, "include": ["segments"] }))
        .await;

    assert_eq!(job["error"]["kind"], "checksum_mismatch");
    let end = BODY.len();
    assert_eq!(job["segments"]["failed"], json!([[0, end]]));
    let piece = &job["checksums"][0];
    assert_eq!(piece["range"], json!([0, end]));
    assert_eq!(piece["status"], "mismatch");
}
