//! A job's category (FEATURES F-3.3): from its name, else its media type,
//! learned again when the probe names the file, and kept once the person
//! sets it; with sorting on, a job no one chose a folder for goes to its
//! category's.

mod support;

use std::path::PathBuf;

use bw_app::{AddJob, AppError, JobChange, NewJob, Settings};
use bw_core::category::CategoryField;
use bw_core::job::State;
use bw_core::locator::Locator;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder, settings};

const FILM: &str = "https://example.com/films/film.mkv";

async fn sorting(protocol: GatedProtocol) -> Fixture {
    let setup = Setup {
        settings: Settings {
            sort_by_category: true,
            ..settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

fn add(url: &str, directory: Option<PathBuf>) -> AddJob {
    AddJob {
        input: Locator::parse(url).expect("URL"),
        directory,
        queue: None,
    }
}

fn chosen(url: &str, category: &str) -> NewJob {
    NewJob {
        category: Some(category.to_owned()),
        ..add(url, None).into()
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_job_takes_the_category_of_its_name() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;

    let job = fixture.engine.add(add(FILM, None)).await.expect("add");

    assert_eq!((job.category.as_str(), job.is_category_chosen), ("video", false));
    assert_eq!(job.directory, Some(folder()), "sorting is off");
}

#[tokio::test(start_paused = true)]
async fn with_sorting_on_a_job_without_a_folder_goes_to_its_categorys() {
    let fixture = sorting(GatedProtocol::open()).await;
    fixture.protocol.suggest(FILM, "film.mkv");

    let job = fixture.engine.add(add(FILM, None)).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(job.directory, Some(folder().join("Video")));
    assert!(
        fixture
            .storage
            .file(&folder().join("Video").join("film.mkv"))
            .is_some()
    );
}

#[tokio::test(start_paused = true)]
async fn with_sorting_on_a_chosen_folder_stays() {
    let fixture = sorting(GatedProtocol::gated_at(BLOCK)).await;
    let elsewhere = folder().join("elsewhere");

    let job = fixture
        .engine
        .add(add(FILM, Some(elsewhere.clone())))
        .await
        .expect("add");

    assert_eq!(job.directory, Some(elsewhere));
    assert!(!job.is_folder_by_category);
}

#[tokio::test(start_paused = true)]
async fn a_name_known_only_after_the_probe_sorts_the_job_then() {
    let fixture = sorting(GatedProtocol::open()).await;
    fixture.protocol.suggest(URL, "report.pdf");

    let job = fixture.engine.add(add(URL, None)).await.expect("add");
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(job.category, "other", "file.bin before the probe");
    assert_eq!(done.category, "documents");
    assert_eq!(done.directory, Some(folder().join("Documents")));
    assert!(
        fixture
            .storage
            .file(&folder().join("Documents").join("report.pdf"))
            .is_some()
    );
}

#[tokio::test(start_paused = true)]
async fn a_media_type_sorts_a_name_without_an_extension() {
    let fixture = sorting(GatedProtocol::open()).await;
    fixture.protocol.suggest_typed(URL, "report", "application/pdf");

    let job = fixture.engine.add(add(URL, None)).await.expect("add");
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(done.category, "documents");
    assert!(
        fixture
            .storage
            .file(&folder().join("Documents").join("report"))
            .is_some()
    );
}

#[tokio::test(start_paused = true)]
async fn a_category_set_by_hand_survives_the_probe_and_a_rename() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    fixture.protocol.suggest(URL, "report.pdf");
    let job = fixture.engine.add(chosen(URL, "video")).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;

    let rename = JobChange {
        name: Some("archive.zip".to_owned()),
        ..JobChange::default()
    };
    let renamed = fixture.engine.update_job(job.id, rename).await.expect("rename");

    assert_eq!(
        (renamed.category.as_str(), renamed.is_category_chosen),
        ("video", true)
    );
    let automatic = JobChange {
        category: Some(None),
        ..JobChange::default()
    };
    let handed_back = fixture
        .engine
        .update_job(job.id, automatic)
        .await
        .expect("update");
    assert_eq!(
        (handed_back.category.as_str(), handed_back.is_category_chosen),
        ("archives", false)
    );
}

#[tokio::test(start_paused = true)]
async fn a_rename_sorts_a_job_whose_category_was_not_set() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let job = fixture.engine.add(add(FILM, None)).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;

    let rename = JobChange {
        name: Some("song.flac".to_owned()),
        ..JobChange::default()
    };
    let renamed = fixture.engine.update_job(job.id, rename).await.expect("rename");

    assert_eq!(renamed.category, "audio");
}

#[tokio::test(start_paused = true)]
async fn a_finished_job_takes_a_new_category_and_nothing_else() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let job = fixture.engine.add(add(FILM, None)).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    let recategorized = JobChange {
        category: Some(Some("documents".to_owned())),
        ..JobChange::default()
    };
    let moved = fixture
        .engine
        .update_job(job.id, recategorized)
        .await
        .expect("update");
    let renamed = JobChange {
        name: Some("other.mkv".to_owned()),
        ..JobChange::default()
    };
    let refused = fixture.engine.update_job(job.id, renamed).await;

    assert_eq!(moved.category, "documents");
    assert!(matches!(refused, Err(AppError::NotAllowed { .. })), "{refused:?}");
}

#[tokio::test(start_paused = true)]
async fn an_unknown_category_adds_nothing() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;

    let refused = fixture.engine.add(chosen(FILM, "films")).await;

    let Err(AppError::Category(refusal)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(
        (refusal.field, refusal.path.as_str()),
        (CategoryField::Category, "category")
    );
    assert!(fixture.engine.jobs().await.expect("jobs").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_resumed_jobs_probe_leaves_its_category_as_it_is() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let job = fixture.engine.add(add(URL, None)).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;
    fixture.engine.pause(job.id).await.expect("pause");
    fixture.protocol.suggest_typed(URL, "file.bin", "application/pdf");

    fixture.engine.resume(job.id).await.expect("resume");
    let probed = fixture
        .wait_for(job.id, |job| job.mime.as_deref() == Some("application/pdf"))
        .await;

    assert_eq!(probed.category, "other", "named after the first probe");
}
