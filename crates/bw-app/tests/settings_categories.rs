//! `categories.builtin` and `categories.user` (FEATURES F-3.3): checked
//! with the place of a refused value, locked by the managed policy like
//! any key, and a category taken away hands its jobs back to the rules.

mod support;

use std::sync::Arc;

use bw_app::{AddJob, AppError, Layers, NewJob};
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::category::{CategoryField, builtin_defaults};
use bw_core::locator::Locator;
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::MemoryStorage;
use serde_json::json;
use support::{BLOCK, Fixture, GatedProtocol, Setup, folder};

const UBUNTU: &str = "https://example.com/ubuntu.iso";

fn isos(name: &str) -> CategorySetting {
    CategorySetting {
        id: "isos".to_owned(),
        name: name.to_owned(),
        extensions: vec![".ISO".to_owned()],
        folder: None,
    }
}

fn user(categories: Vec<CategorySetting>) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(categories),
        ..SettingsPatch::default()
    }
}

fn refusal(result: Result<impl std::fmt::Debug, AppError>) -> (CategoryField, String) {
    match result {
        Err(AppError::Category(refusal)) => (refusal.field, refusal.path),
        other => panic!("not a category refusal: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_persons_category_is_kept_as_given_with_its_extensions_cleaned() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;

    let view = fixture
        .engine
        .patch_settings(&user(vec![isos(" ISOs ")]))
        .await
        .expect("patch");

    let kept = CategorySetting {
        extensions: vec!["iso".to_owned()],
        ..isos("ISOs")
    };
    assert_eq!(view.categories_user, vec![kept]);
}

#[tokio::test(start_paused = true)]
async fn a_refused_category_names_its_place_in_the_list() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let builtin_id = CategorySetting {
        id: "video".to_owned(),
        ..isos("Films")
    };
    let missing_video: Vec<CategorySetting> = builtin_defaults()
        .iter()
        .filter(|category| category.id != "video")
        .map(CategorySetting::from)
        .collect();
    let cases = [
        (user(vec![isos("A"), isos("B")]), "categories.user[1].id"),
        (user(vec![isos("")]), "categories.user[0].name"),
        (user(vec![builtin_id]), "categories.user[0].id"),
        (
            SettingsPatch {
                categories_builtin: Some(missing_video),
                ..SettingsPatch::default()
            },
            "categories.builtin",
        ),
    ];

    for (patch, path) in cases {
        let (field, refused_at) = refusal(fixture.engine.patch_settings(&patch).await);
        assert_eq!(refused_at, path);
        let expected = match path.starts_with("categories.user") {
            true => CategoryField::User,
            false => CategoryField::Builtin,
        };
        assert_eq!(field, expected, "{path}");
    }
    assert!(fixture.engine.settings().categories_user.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_policy_locks_the_persons_categories() {
    let serde_json::Value::Object(values) = json!({ "categories.user": [isos("ISOs")] }) else {
        unreachable!("an object");
    };
    let layers = Layers {
        policy: Some(ManagedPolicy {
            origin: "/etc/bitwire/policy.toml".to_owned(),
            values,
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    };
    let setup = Setup {
        layers,
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;

    let refused = fixture.engine.patch_settings(&user(Vec::new())).await;

    assert!(matches!(refused, Err(AppError::Locked { ref key, .. }) if key == "categories.user"));
    assert_eq!(fixture.engine.settings().categories_user.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_category_taken_away_hands_its_jobs_back_to_the_rules() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    fixture
        .engine
        .patch_settings(&user(vec![isos("ISOs")]))
        .await
        .expect("patch");
    fixture.protocol.suggest(UBUNTU, "ubuntu.iso");
    let add = AddJob {
        input: Locator::parse(UBUNTU).expect("URL"),
        directory: None,
        queue: None,
    };
    let by_name = fixture.engine.add(add.clone()).await.expect("add");
    let by_hand = NewJob {
        category: Some("isos".to_owned()),
        ..add.into()
    };
    let by_hand = fixture.engine.add(by_hand).await.expect("add");
    assert_eq!(by_name.category, "isos", "matched before the built-in ones");

    fixture
        .engine
        .patch_settings(&user(Vec::new()))
        .await
        .expect("patch");

    for id in [by_name.id, by_hand.id] {
        let job = fixture.engine.job(id).await.expect("job");
        assert_eq!(
            (job.category.as_str(), job.is_category_chosen),
            ("disk_images", false)
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_category_folder_that_cannot_take_files_is_refused_with_its_place() {
    let locked = folder().join("locked");
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_read_only_folder(&locked);
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;

    for (missing_or_locked, reason) in [
        (folder().join("missing"), "is not an existing folder"),
        (locked, "is not writable"),
    ] {
        let elsewhere = CategorySetting {
            folder: Some(missing_or_locked.display().to_string()),
            ..isos("ISOs")
        };
        let refused = fixture.engine.patch_settings(&user(vec![elsewhere])).await;

        let Err(AppError::Category(refusal)) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(
            (refusal.field, refusal.path.as_str(), refusal.reason.as_str()),
            (CategoryField::User, "categories.user[0].folder", reason)
        );
    }
    assert!(fixture.engine.settings().categories_user.is_empty());
}

/// The built-in categories with Documents named `name`.
fn documents_named(name: &str) -> SettingsPatch {
    let builtin = builtin_defaults()
        .iter()
        .map(|category| {
            let mut setting = CategorySetting::from(category);
            if category.id == "documents" {
                name.clone_into(&mut setting.name);
            }
            setting
        })
        .collect();
    SettingsPatch {
        categories_builtin: Some(builtin),
        ..SettingsPatch::default()
    }
}

/// Patches that would give two categories one folder, or a name no
/// folder has as it is, and where each is refused.
fn shared_folders() -> [(SettingsPatch, &'static str); 7] {
    let other_id = |name: &str| CategorySetting {
        id: "isos-2".to_owned(),
        ..isos(name)
    };
    let first = "categories.user[0].name";
    [
        (user(vec![isos("a/b")]), first),
        (user(vec![isos("Discs.")]), first),
        (user(vec![isos("CON")]), first),
        (
            user(vec![isos("Stra\u{df}e"), other_id("STRASSE")]),
            "categories.user[1].name",
        ),
        (user(vec![isos("Cafe\u{301}"), other_id("caf\u{e9}")]), first),
        (user(vec![isos("VIDEO")]), first),
        (documents_named("ISOS"), first),
    ]
}

#[tokio::test(start_paused = true)]
async fn no_two_categories_share_a_default_folder() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    fixture
        .engine
        .patch_settings(&user(vec![isos("ISOs")]))
        .await
        .expect("patch");

    for (patch, path) in shared_folders() {
        let (_, refused_at) = refusal(fixture.engine.patch_settings(&patch).await);
        assert_eq!(refused_at, path);
    }
    assert_eq!(fixture.engine.settings().categories_user[0].name, "ISOs");
}
