//! `preview_names` for rows beyond a typed name: one the probe names, one
//! with no name to try, and that a preview leaves nothing behind.

use crate::support::URL;
use crate::support::names::{Scene, done_to, named, names, numbered, row, save, start, will_fail};
use bw_app::{AddJob, Added, NewJob, PreviewRow};
use bw_core::api::names::NamePreview;
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;

#[tokio::test(start_paused = true)]
async fn a_preview_reserves_nothing_and_changes_nothing() {
    let fixture = start(Scene::default(), ConflictPolicy::Rename).await;

    let first = fixture
        .engine
        .preview_names(vec![row(named("free.pdf"))])
        .await
        .map(names);
    let second = fixture
        .engine
        .preview_names(vec![row(named("free.pdf"))])
        .await
        .map(names);
    let jobs = fixture.engine.jobs().await.expect("jobs");
    let job = fixture.engine.add(named("free.pdf")).await.expect("add");

    assert_eq!(first.as_deref().ok(), Some([save("free.pdf")].as_slice()));
    assert_eq!(second.as_deref().ok(), first.as_deref().ok());
    assert!(jobs.is_empty(), "a preview stored a job");
    assert_eq!(job.name, "free.pdf", "a preview left a claim on the name");
}

#[tokio::test(start_paused = true)]
async fn a_row_without_a_typed_name_is_judged_by_the_probed_one_as_the_job_is_after_its_probe() {
    let scene = Scene {
        files: &["file.bin"],
        ..Scene::default()
    };
    for (policy, expected) in [
        (ConflictPolicy::Skip, will_fail(ConflictPolicy::Skip)),
        (ConflictPolicy::Fail, will_fail(ConflictPolicy::Fail)),
        (ConflictPolicy::Rename, numbered("file (1).bin")),
    ] {
        let fixture = start(scene, policy).await;
        let add = || {
            NewJob::from(AddJob {
                input: Locator::parse(URL).expect("URL"),
                directory: None,
                queue: None,
            })
        };
        let probed = PreviewRow {
            job: add(),
            suggested_name: Some("file.bin".to_owned()),
            media_type: None,
        };

        let preview = fixture.engine.preview_names(vec![probed]).await.expect("preview");
        let job = fixture.engine.add(add()).await.expect("add");
        let added = Added {
            jobs: vec![job],
            ..Added::default()
        };

        let observed = done_to(&fixture, &added, (0, "file.bin"), scene.files).await;
        assert_eq!(preview, std::slice::from_ref(&expected), "under {policy:?}");
        assert_eq!(observed, expected, "under {policy:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_row_with_no_name_to_try_or_a_name_no_add_takes_says_so() {
    let fixture = start(Scene::default(), ConflictPolicy::Rename).await;
    let unnamed = PreviewRow {
        job: NewJob {
            name: None,
            ..named("x")
        },
        suggested_name: None,
        media_type: None,
    };

    let preview = fixture
        .engine
        .preview_names(vec![unnamed, row(named("a/b.bin"))])
        .await
        .expect("preview");

    assert_eq!(preview, [NamePreview::Unnamed, NamePreview::InvalidName]);
}
