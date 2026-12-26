//! The order `job.add` refuses a batch with several faults in (ARCHITECTURE §9.2).

use crate::support::{Peer, URL};
use serde_json::{Value, json};

/// Not a torrent, which the torrent gate refuses before the engine looks.
const UNSUPPORTED: &str = "gopher://nowhere.invalid/file.bin";
const PLAIN: &str = "http://example.com/file.bin";
const GONE_QUEUE: &str = "01HF8Q2K0000000000000000QQ";
/// Neither a URL nor an absolute path, so stage 2 refuses it as a link.
const BAD_LINK: &str = "relative-link";
const BAD_QUEUE: &str = "not a queue";
const FIRST_EXTENSION: &str = "plugin:dev.example.releases/main";
const SECOND_EXTENSION: &str = "plugin:dev.example.media/clips";

struct Case {
    what: &'static str,
    params: Value,
    data: Value,
    message: Option<&'static str>,
}

impl Case {
    fn new(what: &'static str, params: Value, data: Value) -> Self {
        Self {
            what,
            params,
            data,
            message: None,
        }
    }

    fn saying(self, word: &'static str) -> Self {
        Self {
            message: Some(word),
            ..self
        }
    }

    fn code(&self) -> i64 {
        match self.data["kind"].as_str() {
            Some("unsupported_locator") => 1201,
            Some("invalid_params") => -32602,
            _ => 1104,
        }
    }
}

fn password() -> Value {
    json!({ "scheme": "password", "userName": "ann", "password": "secret" })
}

fn invalid() -> Value {
    json!({ "kind": "invalid_input" })
}

fn conflict_at(path: &str) -> Value {
    json!({ "kind": "invalid_input", "field": "conflict", "path": path })
}

fn credentials_at(path: &str) -> Value {
    json!({ "kind": "invalid_input", "field": "credentials", "path": path })
}

fn unsupported_at(path: &str) -> Value {
    json!({ "kind": "unsupported_locator", "path": path })
}

fn signed_in(input: &str) -> Value {
    json!({ "input": input, "options": { "credentials": password() } })
}

fn option_cases() -> Vec<Case> {
    let shared_overwrite = json!({ "inputs": [UNSUPPORTED], "options": { "conflict": "overwrite" } });
    let own_overwrite =
        json!({ "inputs": [{ "input": UNSUPPORTED, "options": { "conflict": "overwrite" } }] });
    vec![
        Case::new(
            "shared overwrite",
            shared_overwrite,
            conflict_at("options.conflict"),
        ),
        Case::new(
            "own overwrite",
            own_overwrite,
            conflict_at("inputs[0].options.conflict"),
        ),
        Case::new(
            "row 0's checksum before row 1's input",
            json!({ "inputs": [{ "input": URL, "checksum": "nope0" }, UNSUPPORTED] }),
            invalid(),
        )
        .saying("nope0"),
        Case::new(
            "row 1's checksum before row 0's input",
            json!({ "inputs": [UNSUPPORTED, { "input": URL, "checksum": "nope1" }] }),
            invalid(),
        )
        .saying("nope1"),
        Case::new(
            "row 0's credentials before row 1's input",
            json!({ "inputs": [signed_in(PLAIN), UNSUPPORTED] }),
            credentials_at("inputs[0].options.credentials"),
        ),
        Case::new(
            "row 1's credentials before row 0's input",
            json!({ "inputs": [UNSUPPORTED, signed_in(PLAIN)] }),
            credentials_at("inputs[1].options.credentials"),
        ),
    ]
}

fn engine_cases() -> Vec<Case> {
    let named = |name: &str| json!({ "input": URL, "name": name });
    vec![
        Case::new(
            "the first of two unsupported inputs",
            json!({ "inputs": [UNSUPPORTED, { "input": UNSUPPORTED }] }),
            unsupported_at("inputs[0]"),
        ),
        Case::new(
            "an unsupported entry after a good input",
            json!({ "inputs": [URL, { "input": UNSUPPORTED }, UNSUPPORTED] }),
            unsupported_at("inputs[1].input"),
        ),
        Case::new(
            "a row's name before its input",
            json!({ "inputs": [{ "input": UNSUPPORTED, "name": "a/b.pdf" }] }),
            invalid(),
        ),
        Case::new(
            "row 0's name before row 1's input",
            json!({ "inputs": [named("a/b.pdf"), UNSUPPORTED] }),
            invalid(),
        ),
        Case::new(
            "row 0's input before row 1's name",
            json!({ "inputs": [UNSUPPORTED, named("a/b.pdf")] }),
            unsupported_at("inputs[0]"),
        ),
        Case::new(
            "the input before a queue that is gone",
            json!({ "inputs": [UNSUPPORTED], "options": { "queue": GONE_QUEUE } }),
            unsupported_at("inputs[0]"),
        ),
    ]
}

/// Answers hold one extension, so two are past the bound.
fn bad_answers() -> Value {
    json!({
        FIRST_EXTENSION: { "a": "b" },
        SECOND_EXTENSION: { "a": "b" },
    })
}

/// Step options hold sixteen extensions, so seventeen are past the bound.
fn many_step_options() -> Value {
    let map: serde_json::Map<String, Value> = (0..17)
        .map(|n| (format!("plugin:dev.example.p{n}/main"), json!({ "a": "b" })))
        .collect();
    Value::Object(map)
}

fn plugin_cases() -> Vec<Case> {
    vec![
        Case::new(
            "unknown category with bad answers",
            json!({
                "inputs": [{ "input": URL, "answers": bad_answers() }],
                "options": { "category": "films" },
            }),
            json!({ "kind": "invalid_input", "field": "category", "path": "options.category" }),
        ),
        Case::new(
            "bad answers with a bad checksum",
            json!({
                "inputs": [{ "input": URL, "answers": bad_answers(), "checksum": "nope" }],
            }),
            json!({ "kind": "invalid_params", "path": "inputs[0].answers" }),
        ),
        Case::new(
            "bad shared stepOptions with a bad queue",
            json!({
                "inputs": [URL],
                "options": { "queue": BAD_QUEUE, "stepOptions": many_step_options() },
            }),
            json!({ "kind": "invalid_params" }),
        )
        .saying(BAD_QUEUE),
    ]
}

fn call_before_link_cases() -> Vec<Case> {
    vec![
        Case::new(
            "bad link with a relative folder",
            json!({ "inputs": [BAD_LINK], "options": { "directory": "downloads" } }),
            json!({
                "kind": "invalid_input",
                "field": "directory",
                "path": "options.directory",
                "rule": { "name": "notAbsolute" },
            }),
        ),
        Case::new(
            "bad link with a bad queue",
            json!({ "inputs": [BAD_LINK], "options": { "queue": BAD_QUEUE } }),
            json!({ "kind": "invalid_params" }),
        )
        .saying(BAD_QUEUE),
    ]
}

fn unspecified_case() -> Case {
    Case::new(
        "an unspecified address, which names no host",
        json!({ "inputs": [URL, "http://0.0.0.0/file.bin"] }),
        json!({
            "kind": "unsupported_locator",
            "path": "inputs[1]",
            "rule": { "name": "unspecifiedAddress" },
        }),
    )
    .saying("0.0.0.0")
}

#[tokio::test(start_paused = true)]
async fn a_batch_with_several_faults_is_refused_for_the_first_in_the_order_of_checks() {
    let mut peer = Peer::ready().await;

    for case in option_cases()
        .into_iter()
        .chain(plugin_cases())
        .chain(call_before_link_cases())
        .chain(engine_cases())
        .chain([unspecified_case()])
    {
        let error = peer
            .call("job.add", case.params.clone())
            .await
            .error
            .expect(case.what);

        assert_eq!(
            (error.code, &error.data),
            (case.code(), &case.data),
            "{}",
            case.what
        );
        if let Some(word) = case.message {
            assert!(error.message.contains(word), "{}: {}", case.what, error.message);
        }
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}
