//! `categories.builtin` and `categories.user` from the layers over the
//! stored settings (ARCHITECTURE §12.4): a variable or flag writes the list
//! as JSON, and the managed policy fixes and locks it like any key.

mod support;

use std::ffi::OsString;

use bw_app::{AddJob, AppError, Layers};
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::locator::Locator;
use bw_core::ports::ManagedPolicy;
use serde_json::{Value, json};
use support::{BLOCK, Fixture, GatedProtocol, Setup};

const ISOS: &str = r#"[{ "id": "isos", "name": "ISOs", "extensions": ["iso"] }]"#;
const POLICY: &str = "/etc/bitwire/policy.toml";

async fn start(layers: Layers) -> Result<Fixture, AppError> {
    let setup = Setup {
        layers,
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::gated_at(BLOCK)).await
}

fn policy(value: Value) -> Layers {
    let Value::Object(values) = json!({ "categories.user": value }) else {
        unreachable!("an object");
    };
    Layers {
        policy: Some(ManagedPolicy {
            origin: POLICY.to_owned(),
            values,
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    }
}

async fn category_of_ubuntu(fixture: &Fixture) -> String {
    let add = AddJob {
        input: Locator::parse("https://example.com/ubuntu.iso").expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").category
}

#[tokio::test(start_paused = true)]
async fn a_variable_and_a_flag_write_the_list_as_json() {
    let variable = Layers {
        environment: vec![("BITWIRE_CATEGORIES_USER".to_owned(), OsString::from(ISOS))],
        ..Layers::default()
    };
    let flag = Layers {
        flags: vec![("categories.user".to_owned(), ISOS.to_owned())],
        ..Layers::default()
    };

    for layers in [variable, flag] {
        let fixture = start(layers).await.expect("starts");
        assert_eq!(category_of_ubuntu(&fixture).await, "isos");
    }
}

#[tokio::test(start_paused = true)]
async fn a_layers_refused_list_names_its_place_once() {
    let short = r#"[{ "id": "isos", "name": "" }]"#;
    let cases = [
        (
            vec![("BITWIRE_CATEGORIES_USER".to_owned(), OsString::from(short))],
            "BITWIRE_CATEGORIES_USER: categories.user[0].name must be 1 to 64 characters",
        ),
        (
            vec![("BITWIRE_CATEGORIES_USER".to_owned(), OsString::from("[{"))],
            "BITWIRE_CATEGORIES_USER: categories.user must be JSON",
        ),
    ];

    for (environment, message) in cases {
        let refused = start(Layers {
            environment,
            ..Layers::default()
        })
        .await;
        let Err(AppError::InvalidInput(reason)) = refused else {
            panic!("not refused: {:?}", refused.err());
        };
        assert_eq!(reason, message);
    }
}

#[tokio::test(start_paused = true)]
async fn a_policy_list_the_engine_refuses_stops_the_start() {
    let refused = start(policy(json!([{ "id": "Not An Id", "name": "ISOs" }]))).await;

    let Err(AppError::InvalidPolicy(reason)) = refused else {
        panic!("not refused: {:?}", refused.err());
    };
    assert_eq!(
        reason,
        format!("{POLICY}: categories.user[0].id must be 1 to 64 lowercase letters, digits, and -")
    );
}

#[tokio::test(start_paused = true)]
async fn the_policys_categories_sort_jobs_and_cannot_be_changed() {
    let isos: Value = serde_json::from_str(ISOS).expect("JSON");
    let fixture = start(policy(isos)).await.expect("starts");
    let none = SettingsPatch {
        categories_user: Some(Vec::<CategorySetting>::new()),
        ..SettingsPatch::default()
    };

    let refused = fixture.engine.patch_settings(&none).await;

    assert!(matches!(refused, Err(AppError::Locked { ref key, .. }) if key == "categories.user"));
    assert_eq!(category_of_ubuntu(&fixture).await, "isos");
}
