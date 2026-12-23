//! What a typed name becomes beside files and other jobs' names, for the
//! cases in `api/name-cases.json`, which the preview fake engine's tests
//! run too, so its numbering keeps to the engine's. Every file and job is
//! in place before the preview.

use std::sync::Arc;

use crate::support::names::{named, row};
use crate::support::{Fixture, GatedProtocol, Setup, folder, settings};
use bw_app::Settings;
use bw_core::api::names::NamePreview;
use bw_core::path::ConflictPolicy;
use bw_testkit::fakes::MemoryStorage;
use serde::Deserialize;

const CASES: &str = include_str!("../../../../api/name-cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    about: String,
    name: String,
    policy: ConflictPolicy,
    /// Files in the folder.
    files: Vec<String>,
    /// Names jobs hold in the folder, unfinished.
    held: Vec<String>,
    expected: NamePreview,
}

async fn start(case: &Case) -> Fixture {
    let storage = MemoryStorage::default().with_folder(folder());
    for name in &case.files {
        storage.put_file(folder().join(name), b"theirs");
    }
    let setup = Setup {
        storage: Arc::new(storage),
        settings: Settings {
            conflict: case.policy,
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
    for name in &case.held {
        fixture
            .engine
            .add(named(name))
            .await
            .expect("a job holds the name");
    }
    fixture
}

#[tokio::test(start_paused = true)]
async fn every_shared_case_is_named_as_listed() {
    let cases: Vec<Case> = serde_json::from_str(CASES).expect("the file lists cases");
    assert!(!cases.is_empty());

    for case in cases {
        let fixture = start(&case).await;

        let preview = fixture
            .engine
            .preview_names(vec![row(named(&case.name))])
            .await
            .expect("preview");

        assert_eq!(preview, [case.expected], "{}", case.about);
    }
}
