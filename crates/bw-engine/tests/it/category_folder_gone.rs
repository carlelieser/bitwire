//! A person's category taken out of `categories.user` while another
//! category's folder is gone, over the real file system (FEATURES F-3.3):
//! the engine checks every folder of the list it is given, so it refuses
//! the list with the place of the folder that is gone, and keeps both.

use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AppError, Engine, Layers, Ports, Settings};
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::category::CategoryField;
use bw_core::folder_rule::FolderRule;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink};

fn category(id: &str, name: &str, folder: Option<String>) -> CategorySetting {
    CategorySetting {
        id: id.to_owned(),
        name: name.to_owned(),
        extensions: vec!["bin".to_owned()],
        folder,
    }
}

fn user(categories: Vec<CategorySetting>) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(categories),
        ..SettingsPatch::default()
    }
}

async fn start(downloads: &std::path::Path) -> Engine {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let ports = Ports {
        plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: Arc::new(MemoryState::default()),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
        clock,
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
        instance: bw_testkit::fakes::TEST_INSTANCE,
        data_dir: None,
    };
    let settings = Settings::new(downloads.to_owned());
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}

#[tokio::test]
async fn a_removal_is_refused_with_the_place_of_a_folder_deleted_since_it_was_added() {
    let dir = tempfile::tempdir().expect("temp dir");
    let films_folder = dir.path().join("Films-gone");
    std::fs::create_dir(&films_folder).expect("Films folder");
    let engine = start(dir.path()).await;
    let films = category("films", "Films", Some(films_folder.display().to_string()));
    let raw_data = category("raw-data", "Raw data", None);
    engine
        .patch_settings(&user(vec![films.clone(), raw_data]))
        .await
        .expect("both are added");
    std::fs::remove_dir(&films_folder).expect("folder deleted");

    let refused = engine.patch_settings(&user(vec![films])).await;

    let Err(AppError::Category(refusal)) = refused else {
        panic!("{refused:?}");
    };
    let found = (refusal.field, refusal.path.as_str(), refusal.folder);
    let place = (CategoryField::User, "categories.user[0].folder", Some(FolderRule::NotFound));
    assert_eq!(found, place);
    let kept: Vec<_> = engine.settings().categories.user.iter().map(|category| category.id.clone()).collect();
    assert_eq!(kept, ["films", "raw-data"]);
}
