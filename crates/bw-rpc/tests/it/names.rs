//! `job.previewNames` over the wire: the typed answers, the refusals it
//! shares with `job.add`, and that it adds nothing.

use crate::support::{Peer, URL, folder};
use bw_core::api::{Id, Request};
use bw_testkit::fakes::MemoryStorage;
use serde_json::json;

/// An input no protocol of the test engine takes, and not a torrent, which
/// the torrent gate refuses before the engine looks (A-89).
const UNSUPPORTED: &str = "gopher://nowhere.invalid/file.bin";

#[tokio::test(start_paused = true)]
async fn each_row_is_answered_with_typed_data_and_nothing_is_added() {
    let storage = MemoryStorage::default();
    storage.put_file(folder().join("report.pdf"), b"theirs");
    storage.put_file(folder().join("notes.pdf"), b"theirs");
    let mut peer = Peer::ready_on(storage).await;
    let rows = json!([
        { "input": URL, "name": "report.pdf" },
        { "input": URL, "name": "report.pdf", "conflict": "overwrite" },
        { "input": URL, "name": "report.pdf", "conflict": "skip" },
        { "input": URL, "name": "free.pdf" },
        { "input": URL, "suggestedName": "notes.pdf", "conflict": "fail" },
        { "input": URL },
        { "input": URL, "name": "a/b.pdf" },
    ]);

    let preview = peer.ok("job.previewNames", json!({ "inputs": rows })).await;

    assert_eq!(
        preview["names"],
        json!([
            { "kind": "save_as", "name": "report (1).pdf", "numbered": true },
            { "kind": "replace", "name": "report.pdf" },
            { "kind": "left_out" },
            { "kind": "save_as", "name": "free.pdf", "numbered": false },
            { "kind": "will_fail", "policy": "fail" },
            { "kind": "unnamed" },
            { "kind": "invalid_name" },
        ])
    );
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn overwrite_without_a_name_is_refused_where_it_is_given_as_job_add_does() {
    let mut peer = Peer::ready().await;
    let own = json!({ "inputs": [{ "input": URL, "conflict": "overwrite" }] });
    let shared = json!({ "inputs": [{ "input": URL }], "options": { "conflict": "overwrite" } });
    let refusals = [(own, "inputs[0].conflict"), (shared, "options.conflict")];

    for (params, path) in refusals {
        let error = peer
            .call("job.previewNames", params)
            .await
            .error
            .expect("refused");

        assert_eq!(error.code, 1104);
        assert_eq!(
            error.data,
            json!({ "kind": "invalid_input", "field": "conflict", "path": path })
        );
    }
}

#[tokio::test(start_paused = true)]
async fn rows_are_required() {
    let mut peer = Peer::ready().await;

    let error = peer
        .call("job.previewNames", json!({ "inputs": [] }))
        .await
        .error
        .expect("refused");

    assert_eq!(error.code, -32602);
}

#[tokio::test(start_paused = true)]
async fn more_rows_than_one_call_takes_are_refused_with_the_most_it_takes() {
    let mut peer = Peer::ready().await;
    // Names of their own, so no row is numbered around the others.
    let rows = |count| {
        let rows = (0..count).map(|row| json!({ "input": URL, "name": format!("{row}.pdf") }));
        rows.collect::<Vec<_>>()
    };

    let most = peer
        .call("job.previewNames", json!({ "inputs": rows(500) }))
        .await;
    let error = peer
        .call("job.previewNames", json!({ "inputs": rows(501) }))
        .await
        .error
        .expect("refused");

    assert!(most.error.is_none(), "{:?}", most.error);
    assert_eq!(error.code, -32602);
    assert_eq!(error.data, json!({ "kind": "invalid_params", "maxRows": 500 }));
}

#[tokio::test(start_paused = true)]
async fn an_input_no_protocol_takes_or_a_gone_queue_is_refused_as_job_add_refuses_it() {
    let mut peer = Peer::ready().await;
    let gone = "01HF8Q2K0000000000000000QQ";
    let unsupported = json!([{ "input": URL }, { "input": UNSUPPORTED }]);
    let cases = [
        (
            json!({ "inputs": [URL, UNSUPPORTED] }),
            json!({ "inputs": unsupported }),
            json!({ "kind": "unsupported_locator", "path": "inputs[1]" }),
            json!({ "kind": "unsupported_locator", "path": "inputs[1].input" }),
        ),
        (
            json!({ "inputs": [URL], "options": { "queue": gone } }),
            json!({ "inputs": [{ "input": URL }], "options": { "queue": gone } }),
            json!({ "kind": "not_found" }),
            json!({ "kind": "not_found" }),
        ),
    ];

    for (add, preview, added, previewed) in cases {
        let add = peer.call("job.add", add).await.error.expect("refused");
        let preview = peer
            .call("job.previewNames", preview)
            .await
            .error
            .expect("refused");

        assert_eq!((add.code, add.data), (preview.code, added));
        assert_eq!(preview.data, previewed);
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_preview_waiting_on_the_volume_holds_up_no_later_call() {
    let slow = folder().join("slow.pdf");
    let storage = MemoryStorage::default().with_exists_rendezvous(&slow);
    let mut peer = Peer::ready_on(storage).await;
    let preview = Request::new(
        Id::Number(100),
        "job.previewNames",
        json!({ "inputs": [{ "input": URL, "name": "slow.pdf" }] }),
    );
    let pause = Request::new(Id::Number(101), "job.pause", json!({ "ids": [] }));

    for request in [preview, pause] {
        peer.send_raw(&serde_json::to_vec(&request).expect("request"))
            .await;
    }
    let first = peer.receive().await;
    peer.storage.release_rendezvous();
    let second = peer.receive().await;

    assert_eq!(first.id, Some(Id::Number(101)), "{first:?}");
    assert_eq!(second.id, Some(Id::Number(100)), "{second:?}");
    assert_eq!(
        second.result.expect("answered")["names"],
        json!([{ "kind": "save_as", "name": "slow.pdf", "numbered": false }])
    );
}

#[tokio::test(start_paused = true)]
async fn a_newer_preview_replaces_the_waiting_one_and_waits_for_the_running_one() {
    let slow = folder().join("slow.pdf");
    let storage = MemoryStorage::default().with_exists_rendezvous(&slow);
    let mut peer = Peer::ready_on(storage).await;
    let params = json!({ "inputs": [{ "input": URL, "name": "slow.pdf" }] });
    let previews = (100..103).map(|id| Request::new(Id::Number(id), "job.previewNames", params.clone()));
    let pause = Request::new(Id::Number(103), "job.pause", json!({ "ids": [] }));

    for request in previews.chain([pause]) {
        peer.send_raw(&serde_json::to_vec(&request).expect("request"))
            .await;
    }
    let mut responses = Vec::new();
    for answered in 0..4 {
        if answered == 2 {
            peer.storage.release_rendezvous();
        }
        responses.push(peer.receive().await);
    }

    let ids: Vec<_> = responses.iter().map(|response| response.id.clone()).collect();
    let expected = [101, 103, 100, 102].map(|id| Some(Id::Number(id)));
    assert_eq!(ids, expected);
    let refusal = responses[0].error.as_ref().expect("superseded");
    assert_eq!(
        (refusal.code, &refusal.data),
        (1502, &json!({ "kind": "superseded" }))
    );
    let saved = json!([{ "kind": "save_as", "name": "slow.pdf", "numbered": false }]);
    for answered in &responses[2..] {
        assert_eq!(answered.result.as_ref().expect("answered")["names"], saved);
    }
    // The running preview waited out the volume alone: the replaced one
    // never checked it, and the newest only once the first was answered.
    assert_eq!(peer.storage.rendezvous_arrivals(), 2);
}
