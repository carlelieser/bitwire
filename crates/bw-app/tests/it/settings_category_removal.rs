//! Taking a category out of `categories.user` while another category's
//! folder is gone (FEATURES F-3.3, §5 "Settings", Categories): the engine
//! checks every folder of the list it is given, and refuses it with the
//! place of the folder that is gone.

use std::path::Path;
use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, folder};
use bw_app::AppError;
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::category::CategoryField;
use bw_core::folder_rule::FolderRule;
use bw_testkit::fakes::MemoryStorage;

fn category(id: &str, name: &str, folder: Option<&Path>) -> CategorySetting {
    CategorySetting {
        id: id.to_owned(),
        name: name.to_owned(),
        extensions: vec!["mkv".to_owned()],
        folder: folder.map(|path| path.display().to_string()),
    }
}

fn user(categories: Vec<CategorySetting>) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(categories),
        ..SettingsPatch::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_removal_is_refused_with_the_place_of_another_categorys_folder_that_is_gone() {
    let films_folder = folder().join("Films-gone");
    let storage = Arc::new(
        MemoryStorage::default()
            .with_folder(folder())
            .with_folder(&films_folder),
    );
    let setup = Setup {
        storage: storage.clone(),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;
    let films = category("films", "Films", Some(&films_folder));
    let raw_data = category("raw-data", "Raw data", None);
    let both = user(vec![films.clone(), raw_data]);
    fixture.engine.patch_settings(&both).await.expect("both are added");
    storage.drop_folder(&films_folder);

    let refused = fixture.engine.patch_settings(&user(vec![films])).await;

    let Err(AppError::Category(refusal)) = refused else {
        panic!("{refused:?}");
    };
    let found = (refusal.field, refusal.path.as_str(), refusal.folder);
    assert_eq!(
        found,
        (CategoryField::User, "categories.user[0].folder", Some(FolderRule::NotFound))
    );
    let kept: Vec<_> = fixture
        .engine
        .settings()
        .categories
        .user
        .iter()
        .map(|category| category.id.clone())
        .collect();
    assert_eq!(kept, ["films", "raw-data"]);
}
