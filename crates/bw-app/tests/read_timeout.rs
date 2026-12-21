//! The engine owns the read timeout: every probe and range request carries
//! `connections.read_timeout` as it was when the attempt began.

mod support;

use std::time::Duration;

use bw_app::AddJob;
use bw_core::api::settings::SettingsPatch;
use bw_core::locator::Locator;
use bw_core::request::RequestOptions;
use support::{Fixture, GatedProtocol, URL};

fn read_timeouts(requests: &[RequestOptions]) -> Vec<Option<Duration>> {
    requests.iter().map(|options| options.read_timeout).collect()
}

#[tokio::test]
async fn a_new_read_timeout_applies_from_the_next_attempt() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    let probe_and_open = fixture.protocol.requested(2).await;

    let patch = SettingsPatch {
        read_timeout: Some("1m".to_owned()),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&patch).await.expect("patch");
    fixture.engine.pause(id).await.expect("pause");
    let first_attempt = fixture.protocol.requested(probe_and_open.len()).await;
    fixture.engine.resume(id).await.expect("resume");
    let both = fixture.protocol.requested(first_attempt.len() + 2).await;

    let thirty = Some(Duration::from_secs(30));
    let minute = Some(Duration::from_secs(60));
    assert_eq!(read_timeouts(&probe_and_open), [thirty, thirty]);
    assert!(
        read_timeouts(&first_attempt)
            .iter()
            .all(|timeout| *timeout == thirty)
    );
    let second_attempt = &both[first_attempt.len()..];
    assert_eq!(read_timeouts(second_attempt)[..2], [minute, minute]);
}
