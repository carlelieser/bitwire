//! Every fake passes its port's contract (M0 exit criterion).

use std::path::Path;

use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{Resolution, ResolvedResource};
use bw_core::request::SourceRef;
use bw_core::time::Timestamp;
use bw_testkit::contract;
use bw_testkit::fakes::{
    FakeClock, FnvVerifier, MemoryCredentials, MemoryProtocol, MemoryStorage, RecordingSink, StaticResolver,
};
use bytes::Bytes;

fn locator(url: &str) -> Locator {
    Locator::parse(url).expect("fixture URL")
}

#[tokio::test]
async fn fake_clock_meets_the_contract() {
    contract::clock::run(&FakeClock::new(Timestamp(1_700_000_000))).await;
}

#[tokio::test]
async fn memory_credentials_meet_the_contract() {
    contract::credentials::run(&MemoryCredentials::default()).await;
}

#[tokio::test]
async fn memory_storage_meets_the_contract() {
    let root = std::env::temp_dir();
    contract::storage::run(&MemoryStorage::default().with_folder(&root), &root).await;
}

#[tokio::test]
async fn memory_storage_opens_only_beneath_a_folder() {
    let root = std::env::temp_dir().join("beneath");
    let outside = std::env::temp_dir().join("outside");
    let storage = MemoryStorage::default().with_folder(&root);
    let link_folder = |at: &Path, points_to: &Path| storage.put_link(at, points_to);
    let link_file = |at: &Path, points_to: &Path| {
        storage.put_link(at, points_to);
        Ok(())
    };
    let sandbox = contract::storage::beneath::Sandbox {
        root: &root,
        outside: &outside,
        link_folder: &link_folder,
        link_file: &link_file,
    };
    contract::storage::beneath::run(&storage, &sandbox).await;
}

#[tokio::test]
async fn memory_protocol_meets_the_contract() {
    let body = Bytes::from_static(b"0123456789abcdefghijklmnopqrstuvwxyz");
    let source = SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: locator("https://example.com/alphabet"),
        state: None,
    };
    let protocol = MemoryProtocol::default();
    protocol.serve(&source.locator, body.clone());

    contract::protocol::run(&protocol, &contract::protocol::Fixture { source, body }).await;
}

#[tokio::test]
async fn static_resolver_meets_the_contract() {
    let page = locator("https://example.com/page");
    let file = ResolvedResource::new("file.iso", locator("https://cdn.example.com/file.iso"));
    let resolution = Resolution {
        resources: vec![file],
        ..Resolution::default()
    };
    let resolver = StaticResolver::default().answer(page.clone(), resolution);
    let fixture = contract::resolver::Fixture {
        handled: page,
        unhandled: locator("https://example.org/other"),
    };

    contract::resolver::run(&resolver, &fixture).await;
}

#[tokio::test]
async fn fnv_verifier_meets_the_contract() {
    contract::verify::run(&FnvVerifier::default()).await;
}

#[test]
fn recording_sink_meets_the_contract() {
    let sink = RecordingSink::default();

    contract::events::run(&sink);

    assert_eq!(sink.events().len(), 10_000);
}

#[tokio::test]
async fn memory_state_meets_the_contract() {
    contract::state::run(&bw_testkit::fakes::MemoryState::default()).await;
}

#[tokio::test]
async fn memory_plugin_state_meets_the_contract() {
    contract::plugins::run(&bw_testkit::fakes::MemoryState::default()).await;
}
