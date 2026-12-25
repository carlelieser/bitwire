//! `clipboard.enabled` and `clipboard.extensions` (ARCHITECTURE §12.4).

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{AppError, ConfigFile, Layers, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};

fn extensions(list: &[&str]) -> SettingsPatch {
    SettingsPatch {
        clipboard_extensions: Some(list.iter().map(|item| (*item).to_owned()).collect()),
        ..SettingsPatch::default()
    }
}

#[tokio::test(start_paused = true)]
async fn the_monitor_is_off_and_offers_the_listed_archives_and_installers() {
    let setup = Setup {
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    let json = serde_json::to_value(fixture.engine.settings()).expect("serialize");

    assert_eq!(json["clipboard.enabled"], false);
    assert_eq!(
        json["clipboard.extensions"],
        json!(["iso", "zip", "dmg", "exe", "msi", "7z", "rar"])
    );
}

#[tokio::test(start_paused = true)]
async fn a_patch_turns_the_monitor_on_and_keeps_extensions_as_clean_lowercase_names() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let change = SettingsPatch {
        clipboard_enabled: Some(true),
        ..extensions(&[".ISO", "Zip", " 7z ", "iso"])
    };

    let view = fixture.engine.patch_settings(&change).await.expect("patch");

    assert!(view.clipboard.enabled);
    assert_eq!(view.clipboard.extensions, ["iso", "zip", "7z"]);
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(restarted.engine.settings(), view);
}

#[tokio::test(start_paused = true)]
async fn an_extension_that_is_not_one_changes_nothing() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let before = fixture.engine.settings();
    let too_long = "a".repeat(17);
    let many: Vec<String> = (0..65).map(|number| format!("e{number}")).collect();

    for list in [
        vec![""],
        vec!["tar.gz"],
        vec!["i so"],
        vec!["/iso"],
        vec![too_long.as_str()],
    ] {
        let result = fixture.engine.patch_settings(&extensions(&list)).await;
        assert!(
            matches!(result, Err(AppError::InvalidInput(_))),
            "{list:?} gave {result:?}"
        );
    }
    let too_many = SettingsPatch {
        clipboard_extensions: Some(many),
        ..SettingsPatch::default()
    };
    let result = fixture.engine.patch_settings(&too_many).await;
    assert!(matches!(result, Err(AppError::InvalidInput(_))), "{result:?}");

    assert_eq!(fixture.engine.settings(), before);
}

/// The value is the person's: the refusal names the key and the entry's
/// place, never what it holds (A-123 R2).
#[tokio::test(start_paused = true)]
async fn a_refused_extension_is_named_by_its_place_never_quoted() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let result = fixture
        .engine
        .patch_settings(&extensions(&["iso", "S3NT1NEL/S3NT1NEL"]))
        .await;

    let Err(AppError::InvalidInput(reason)) = result else {
        panic!("{result:?}");
    };
    assert!(!reason.contains("S3NT1NEL"), "{reason}");
    assert!(
        reason.contains("has entry 2, which is not a file extension"),
        "{reason}"
    );
}

#[tokio::test(start_paused = true)]
async fn an_empty_list_is_allowed_and_offers_nothing() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let view = fixture
        .engine
        .patch_settings(&extensions(&[]))
        .await
        .expect("patch");

    assert!(view.clipboard.extensions.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_variable_lists_extensions_between_commas_and_a_file_lists_them_as_an_array() {
    let file = |values: Value| {
        let Value::Object(values) = values else {
            panic!("an object");
        };
        Some(ConfigFile {
            path: folder().join("config.toml"),
            values,
            ..ConfigFile::default()
        })
    };
    let from_file = Setup {
        layers: Layers {
            file: file(json!({ "clipboard.extensions": ["pdf", "epub"], "clipboard.enabled": true })),
            ..Layers::default()
        },
        ..Setup::default()
    };
    let from_variable = Setup {
        layers: Layers {
            environment: vec![("BITWIRE_CLIPBOARD_EXTENSIONS".to_owned(), "mp4, MKV".into())],
            ..Layers::default()
        },
        ..Setup::default()
    };

    let in_file = Fixture::start_with(from_file, GatedProtocol::open())
        .await
        .engine
        .settings();
    let in_variable = Fixture::start_with(from_variable, GatedProtocol::open())
        .await
        .engine
        .settings();

    assert_eq!(in_file.clipboard.extensions, ["pdf", "epub"]);
    assert!(in_file.clipboard.enabled);
    assert_eq!(in_variable.clipboard.extensions, ["mp4", "mkv"]);
}
