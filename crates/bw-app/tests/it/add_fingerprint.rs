//! The fingerprint stored with an add key is of the row's canonical form
//! (ARCHITECTURE §9.2), which is part of the stored format: a fingerprint
//! stored now must match its row in every later version. The row here
//! gives every field the form holds, so a change to any changes the hash.

use crate::support::{Fixture, GatedProtocol, URL, folder};
use bw_app::{AddJob, Batch, Facts, NewJob};
use bw_core::add_key::{AddKey, Fingerprint, folder_form};
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::plugin::PluginValues;
use bw_core::ports::StatePort;
use bw_core::request::{Credentials, Login, Referrer, RequestContext, Secret};

const DIGEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

fn request(input: &Locator) -> RequestContext {
    let login = Login::Password {
        user_name: Secret::new("me"),
        password: Secret::new("secret"),
    };
    let referrer = url::Url::parse("https://example.com/page").expect("referrer");
    RequestContext {
        cookies: Some(Secret::new("session=abc")),
        headers: vec![
            ("X-B".to_owned(), Secret::new("2")),
            ("x-a".to_owned(), Secret::new("1")),
            ("X-A".to_owned(), Secret::new("3")),
        ],
        referrer: Some(Referrer::new(referrer)),
        user_agent: Some("Agent/1".to_owned()),
        credentials: Some(Credentials {
            login,
            can_send_unencrypted: true,
        }),
        ..RequestContext::default()
    }
    .bound_to(input)
}

/// The canonical form of the row `every_field` makes.
fn form(queue: &str) -> String {
    let directory = folder_form(&folder());
    let request = r#"{"allowUnencrypted":true,"answers":[],"cookies":true,"credentials":"password","headers":["x-a","x-a","x-b"],"referrer":true,"userAgent":"Agent/1"}"#;
    format!(
        r#"{{"category":"other","checksums":["user:sha256:{DIGEST}"],"conflict":"skip","directory":"{directory}","downloadLimit":5000,"input":"{URL}","maxConnections":4,"name":"a.iso","queue":"{queue}","request":{request}}}"#
    )
}

#[tokio::test(start_paused = true)]
async fn a_rows_fingerprint_is_of_its_canonical_form() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let key = AddKey::parse("0f1e2d3c4b5a69788796a5b4c3d2e1f0").expect("a key");
    let queue = fixture.engine.default_queue();
    let input = Locator::parse(URL).expect("URL");
    let job = AddJob {
        input: input.clone(),
        directory: Some(folder()),
        queue: Some(queue),
    };
    let checksum = Checksum::from_text(&format!("sha256:{DIGEST}"), ChecksumOrigin::User).expect("checksum");
    let row = NewJob {
        name: Some("a.iso".to_owned()),
        checksums: vec![checksum],
        conflict: Some(ConflictPolicy::Skip),
        context: request(&input),
        max_connections: Some(4),
        category: Some("other".to_owned()),
        download_limit: Some(5_000),
        key: Some(key.clone()),
        ..job.into()
    };

    fixture
        .engine
        .add_all(vec![row], OnDuplicate::Error)
        .await
        .expect("add");

    let held = fixture.state.held_keys(&[key]).await.expect("read");
    let stored: Vec<Fingerprint> = held.iter().map(|held| held.fingerprint).collect();
    assert_eq!(stored, [Fingerprint::of(form(&queue.to_string()).as_bytes())]);
}

/// The fingerprint of one keyed row of `URL` whose plugin values are
/// `answer`, a quality for one resolver, or none.
async fn plugin_row_fingerprint(fixture: &Fixture, key: &str, answer: Option<&str>) -> Fingerprint {
    let key = AddKey::parse(key).expect("a key");
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: Some(folder()),
        queue: None,
    };
    let fields = answer.map(|value| vec![("quality".to_owned(), Secret::new(value))]);
    let plugin = PluginValues {
        answers: fields
            .into_iter()
            .map(|fields| ("plugin:dev.example.media/clips".to_owned(), fields))
            .collect(),
        step_options: Vec::new(),
    };
    let row = NewJob {
        context: RequestContext {
            plugin,
            ..RequestContext::default()
        },
        key: Some(key.clone()),
        ..job.into()
    };
    let added = fixture.engine.add_all(vec![row], OnDuplicate::Add).await;
    added.expect("add");
    let held = fixture.state.held_keys(&[key]).await.expect("read");
    held.first().expect("held").fingerprint
}

#[tokio::test(start_paused = true)]
async fn plugin_values_count_by_their_fields_and_never_their_values() {
    let fixture = Fixture::start(GatedProtocol::held()).await;

    let high = plugin_row_fingerprint(&fixture, "10000000000000000000000000000001", Some("1080p")).await;
    let low = plugin_row_fingerprint(&fixture, "10000000000000000000000000000002", Some("480p")).await;
    let none = plugin_row_fingerprint(&fixture, "10000000000000000000000000000003", None).await;

    assert_eq!(high, low, "a value counts by presence only (A-96)");
    assert_ne!(
        high, none,
        "a row that sends plugin values is not one that sends none"
    );
}

#[tokio::test(start_paused = true)]
async fn a_rows_facts_and_starting_paused_enter_its_canonical_form() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let key = AddKey::parse("20000000000000000000000000000001").expect("a key");
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: Some(folder()),
        queue: None,
    };
    let facts = Facts {
        mime: Some("application/zip".to_owned()),
        size: Some(12),
        suggested_name: Some("a.zip".to_owned()),
    };
    let row = NewJob {
        facts,
        key: Some(key.clone()),
        ..job.into()
    };
    let batch = Batch {
        on_duplicate: OnDuplicate::Error,
        start: AddStart::Paused,
    };

    fixture.engine.add_batch(vec![row], batch).await.expect("add");

    let directory = folder_form(&folder());
    let facts = r#"{"mime":"application/zip","size":12,"suggestedName":"a.zip"}"#;
    let request = r#"{"answers":[],"headers":[]}"#;
    let form = format!(
        r#"{{"checksums":[],"directory":"{directory}","facts":{facts},"input":"{URL}","paused":true,"request":{request}}}"#
    );
    let held = fixture.state.held_keys(&[key]).await.expect("read");
    let stored: Vec<Fingerprint> = held.iter().map(|held| held.fingerprint).collect();
    assert_eq!(stored, [Fingerprint::of(form.as_bytes())]);
}
