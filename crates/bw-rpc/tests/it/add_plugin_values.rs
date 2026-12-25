//! `job.add`'s plugin values (PLUGINS §7.5 "The add dialog", A-97): an
//! entry's `answers` and `stepOptions`, and the call's
//! `options.stepOptions`, are taken, bounded, and stored sealed with each
//! job's request context, where a resolver reads only the answers keyed by
//! it and a step only the options keyed by it.

use bw_core::ids::JobId;
use bw_core::request::{RequestContext, Secret};
use serde_json::{Value, json};

use crate::support::{Peer, URL};

const RESOLVER: &str = "plugin:dev.example.releases/main";
const OTHER_RESOLVER: &str = "plugin:dev.example.media/clips";
const STEP: &str = "plugin:dev.example.releases/unpack";
const BATCH: &str = "plugin:dev.example.releases/pack";

/// The sealed request context of the first job `added` lists.
async fn context_of(peer: &Peer, added: &Value) -> RequestContext {
    let id: JobId = added["ids"][0]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("job id");
    peer.engine.request_context(id).await.expect("opens")
}

fn pairs(values: &[(String, Secret)]) -> Vec<(&str, &str)> {
    values
        .iter()
        .map(|(key, value)| (key.as_str(), value.expose()))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_plugin_add_is_stored_and_its_resolver_and_steps_read_their_own_values() {
    let mut peer = Peer::ready().await;
    let entry = json!({
        "input": URL,
        "answers": { RESOLVER: { "quality": "720p", "count": 3, "tags": ["a", "b"] } },
        "stepOptions": { STEP: { "keep": true, "names": { "a": "b" } } },
        "mime": "application/zip",
        "suggestedName": "a.zip",
        "size": 12,
    });
    let options = json!({ "start": "paused", "stepOptions": { BATCH: { "level": 7 } } });

    let added = peer
        .ok("job.add", json!({ "inputs": [entry], "options": options }))
        .await;

    let context = context_of(&peer, &added).await;
    assert_eq!(
        pairs(&context.answers_for(RESOLVER)),
        [("count", "3"), ("quality", "720p"), ("tags", r#"["a","b"]"#)]
    );
    assert_eq!(
        pairs(&context.step_options_for(STEP)),
        [("keep", "true"), ("names", r#"{"a":"b"}"#)]
    );
    assert_eq!(pairs(&context.step_options_for(BATCH)), [("level", "7")]);
}

#[tokio::test(start_paused = true)]
async fn answers_for_another_resolver_reach_no_other_and_refuse_nothing() {
    let mut peer = Peer::ready().await;
    let entry = json!({ "input": URL, "answers": { OTHER_RESOLVER: { "subtitles": "en" } } });

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": [entry], "options": { "start": "paused" } }),
        )
        .await;

    let context = context_of(&peer, &added).await;
    assert!(context.answers_for(RESOLVER).is_empty());
    assert!(context.step_options_for(OTHER_RESOLVER).is_empty());
    assert_eq!(pairs(&context.answers_for(OTHER_RESOLVER)), [("subtitles", "en")]);
}
