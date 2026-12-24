//! The fingerprint stored with an add key is of the row's canonical form
//! (ARCHITECTURE §9.2), which is part of the stored format: a fingerprint
//! stored now must match its row in every later version.

use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::{AddJob, NewJob};
use bw_core::add_key::AddKey;
use bw_core::api::add::OnDuplicate;
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::request::{RequestContext, Secret};

/// The SHA-256 of
/// `{"checksums":[],"input":"https://example.com/files/file.bin","maxConnections":4,"request":{"answers":[],"cookies":true,"headers":[]}}`.
const STORED: &str = "b0795a279fbb35b586505c2b1ab085e68eef477c7b47ac7899d6eceddf034e7a";

#[tokio::test(start_paused = true)]
async fn a_rows_fingerprint_is_of_its_canonical_form() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let key = AddKey::parse("0f1e2d3c4b5a69788796a5b4c3d2e1f0").expect("a key");
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let row = NewJob {
        max_connections: Some(4),
        context: RequestContext {
            cookies: Some(Secret::new("session=abc")),
            ..RequestContext::default()
        },
        key: Some(key.clone()),
        ..job.into()
    };

    fixture
        .engine
        .add_all(vec![row], OnDuplicate::Error)
        .await
        .expect("add");

    let held = fixture.state.held_keys(&[key]).await.expect("read");
    let stored: Vec<String> = held.iter().map(|held| held.fingerprint.to_hex()).collect();
    assert_eq!(stored, [STORED]);
}
