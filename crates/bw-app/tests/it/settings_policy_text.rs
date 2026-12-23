//! Policy values a system keeps as text, such as a registry string for a
//! number or a list, are read as the text of a variable is (ARCHITECTURE
//! §12.4).

mod support;

use std::sync::Arc;

use bw_app::{AppError, Layers};
use bw_core::api::settings::{IgnoredReason, SettingLayer};
use bw_core::ports::ManagedPolicy;
use support::{Fixture, GatedProtocol, Setup};

const ORIGIN: &str = r"HKEY_LOCAL_MACHINE\Software\Policies\Bitwire";

fn texts(entries: &[(&str, &str)]) -> Layers {
    let texts = entries
        .iter()
        .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
        .collect();
    Layers {
        policy: Some(ManagedPolicy {
            origin: ORIGIN.to_owned(),
            texts,
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    }
}

async fn start(layers: Layers) -> Result<Fixture, AppError> {
    let setup = Setup {
        layers,
        state: Arc::default(),
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open()).await
}

#[tokio::test(start_paused = true)]
async fn text_for_a_number_a_list_and_a_switch_reads_as_a_variable_would() {
    let layers = texts(&[
        ("connections.per_job", "3"),
        ("clipboard.extensions", "iso, zip"),
        ("update.check", "false"),
    ]);

    let view = start(layers).await.expect("starts").engine.settings();

    assert_eq!(view.connections_per_job, 3);
    assert_eq!(view.clipboard_extensions, ["iso", "zip"]);
    assert!(!view.update_check);
    assert_eq!(view.sources["connections.per_job"].layer, SettingLayer::Policy);
}

#[tokio::test(start_paused = true)]
async fn text_that_is_not_of_its_keys_kind_refuses_the_start_naming_the_policy_and_the_key() {
    let refused = start(texts(&[("connections.per_job", "many")])).await;

    let Err(AppError::InvalidPolicy(reason)) = refused else {
        panic!("refused for another reason: {:?}", refused.map(|_| ()));
    };
    assert!(reason.contains(ORIGIN), "{reason}");
    assert!(reason.contains("connections.per_job"), "{reason}");
}

#[tokio::test(start_paused = true)]
async fn text_for_a_key_no_setting_has_is_listed_not_refused() {
    let view = start(texts(&[("remote.listen", "127.0.0.1:1")]))
        .await
        .expect("starts")
        .engine
        .settings();

    let listed = view.policy.expect("a policy").ignored_keys;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].key, "remote.listen");
    assert_eq!(listed[0].reason, IgnoredReason::NoSuchSetting);
}
