//! `preview_names` with "Sort into category folders" on: a job's plan
//! places its file by the type the probe reports once the name has no
//! extension a category knows, so the preview looks for clashes in that
//! folder; a queue with a folder of its own is not sorted.

mod support;

use bw_app::{NewJob, NewQueue, PreviewRow};
use bw_core::api::add::OnDuplicate;
use bw_core::api::names::NamePreview;
use bw_core::path::ConflictPolicy;
use support::folder;
use support::names::{Scene, done_to, from_link, named, numbered, start};

const LINK: &str = "https://example.com/files/download?id=3";
const PDF: &str = "application/pdf";

/// A row, the name it ends up wanting, and the type its probe reports.
struct Sorted {
    label: &'static str,
    job: fn() -> NewJob,
    probed: Option<&'static str>,
    wanted: &'static str,
    files: &'static [&'static str],
    expected: NamePreview,
}

fn cases() -> Vec<Sorted> {
    vec![
        Sorted {
            label: "a probed name without an extension, of a type sorting knows",
            job: || from_link(LINK),
            probed: Some("report"),
            wanted: "report",
            files: &["Documents/report"],
            expected: numbered("report (1)"),
        },
        Sorted {
            label: "a typed name without an extension, of a type sorting knows",
            job: || NewJob {
                job: from_link(LINK).job,
                ..named("minutes")
            },
            probed: None,
            wanted: "minutes",
            files: &["Documents/minutes"],
            expected: numbered("minutes (1)"),
        },
    ]
}

#[tokio::test(start_paused = true)]
async fn the_preview_looks_in_the_folder_the_probed_type_sorts_into() {
    for case in cases() {
        let scene = Scene {
            files: case.files,
            is_sorting: true,
            ..Scene::default()
        };
        let fixture = start(scene, ConflictPolicy::Rename).await;
        fixture
            .protocol
            .suggest_typed(LINK, case.probed.unwrap_or(case.wanted), PDF);
        let row = PreviewRow {
            job: (case.job)(),
            suggested_name: case.probed.map(str::to_owned),
            media_type: Some(PDF.to_owned()),
        };

        let preview = fixture.engine.preview_names(vec![row]).await.expect("preview");
        let added = fixture
            .engine
            .add_all(vec![(case.job)()], OnDuplicate::Add)
            .await
            .expect("add");

        let observed = done_to(&fixture, &added, (0, case.wanted), case.files).await;
        assert_eq!(preview, [observed], "{}", case.label);
        assert_eq!(preview, [case.expected], "{}", case.label);
    }
}

#[tokio::test(start_paused = true)]
async fn a_queue_with_its_own_folder_is_not_sorted() {
    let scene = Scene {
        files: &["queued/report"],
        is_sorting: true,
        ..Scene::default()
    };
    let fixture = start(scene, ConflictPolicy::Rename).await;
    fixture.protocol.suggest_typed(LINK, "report", PDF);
    let queue = fixture
        .engine
        .create_queue(NewQueue {
            name: "Queued".to_owned(),
            max_active: 1,
            directory: Some(folder().join("queued")),
            download_limit: None,
        })
        .await
        .expect("queue");
    let job = || {
        let mut job = from_link(LINK);
        job.job.queue = Some(queue.id);
        job
    };
    let row = PreviewRow {
        job: job(),
        suggested_name: Some("report".to_owned()),
        media_type: Some(PDF.to_owned()),
    };

    let preview = fixture.engine.preview_names(vec![row]).await.expect("preview");
    let added = fixture
        .engine
        .add_all(vec![job()], OnDuplicate::Add)
        .await
        .expect("add");

    let observed = done_to(&fixture, &added, (0, "report"), scene.files).await;
    assert_eq!(preview, [observed]);
    assert_eq!(preview, [numbered("report (1)")]);
}
