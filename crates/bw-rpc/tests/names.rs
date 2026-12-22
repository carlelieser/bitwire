//! `job.previewNames` over the wire: the typed answers, the refusals it
//! shares with `job.add`, and that it adds nothing.

mod support;

use bw_testkit::fakes::MemoryStorage;
use serde_json::json;
use support::{Peer, URL, folder};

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
