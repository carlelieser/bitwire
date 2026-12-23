//! A job whose folder follows its category (FEATURES F-3.3) never takes
//! the name another job holds in the folder it moves to.

mod support;

use std::path::{Path, PathBuf};

use bw_app::{AddJob, NewJob, NewQueue, Settings};
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::category::builtin_defaults;
use bw_core::ids::QueueId;
use bw_core::job::State;
use bw_core::locator::Locator;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, settings};

const REPORT: &str = "report.pdf";

async fn sorting() -> Fixture {
    let setup = Setup {
        settings: Settings {
            sort_by_category: true,
            ..settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await
}

fn named(directory: Option<PathBuf>, queue: Option<QueueId>) -> NewJob {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory,
        queue,
    };
    NewJob {
        name: Some(REPORT.to_owned()),
        ..add.into()
    }
}

async fn held_queue(fixture: &Fixture) -> QueueId {
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let held = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(held).await.expect("pause");
    held
}

fn documents_in(folder: &Path) -> SettingsPatch {
    let builtin = builtin_defaults()
        .iter()
        .map(|category| {
            let mut setting = CategorySetting::from(category);
            if category.id == "documents" {
                setting.folder = Some(folder.display().to_string());
            }
            setting
        })
        .collect();
    SettingsPatch {
        categories_builtin: Some(builtin),
        ..SettingsPatch::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_following_job_is_numbered_when_its_category_moves_onto_a_taken_name() {
    let fixture = sorting().await;
    let elsewhere = folder().join("elsewhere");
    let first = fixture
        .engine
        .add(named(Some(elsewhere.clone()), None))
        .await
        .expect("add");
    fixture
        .wait_for(first.id, |job| job.completed_bytes == BLOCK)
        .await;
    fixture.engine.pause(first.id).await.expect("pause");
    let held = held_queue(&fixture).await;
    let second = fixture.engine.add(named(None, Some(held))).await.expect("add");
    assert_eq!(second.directory, Some(folder().join("Documents")));

    fixture
        .engine
        .patch_settings(&documents_in(&elsewhere))
        .await
        .expect("patch");
    fixture.engine.resume_queue(held).await.expect("resume");
    let running = fixture
        .wait_for(second.id, |job| job.completed_bytes == BLOCK)
        .await;

    assert_eq!(
        (running.name.as_str(), running.directory.as_deref()),
        ("report (1).pdf", Some(elsewhere.as_path()))
    );
    fixture.protocol.release();
    fixture.engine.resume(first.id).await.expect("resume");
    fixture.wait_for_state(first.id, State::Complete).await;
    fixture.wait_for_state(second.id, State::Complete).await;
    for name in [REPORT, "report (1).pdf"] {
        let file = fixture.storage.file(&elsewhere.join(name));
        assert_eq!(file.as_deref(), Some(&body()[..]), "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_following_job_holds_its_name_in_the_folder_its_category_moved_to() {
    let fixture = sorting().await;
    let elsewhere = folder().join("elsewhere");
    let held = held_queue(&fixture).await;
    fixture.engine.add(named(None, Some(held))).await.expect("add");
    fixture
        .engine
        .patch_settings(&documents_in(&elsewhere))
        .await
        .expect("patch");

    let added = fixture
        .engine
        .add(named(Some(elsewhere), None))
        .await
        .expect("add");

    assert_eq!(added.name, "report (1).pdf");
}
