//! A saved proxy password is bound to the proxy's kind, host, port and
//! user (A-105): a change of any, by a write or by a fixed layer at a
//! start, makes it unsaved in that change and deletes it, and
//! `proxy.passwordRemoved` says which (P-124) until a password is saved or
//! the user is emptied. Until the delete succeeds it is never sent.

use crate::proxy_password::{another, password, restarted, save, saved, stored, user};
use crate::support::{Fixture, GatedProtocol, Setup, idle};
use bw_app::Layers;
use bw_core::api::settings::SettingsPatch;
use bw_core::ports::{FailureDetail, ManagedPolicy};
use bw_core::proxy::{PasswordRemoved, ProxyKind};
use bw_core::request::Secret;
use serde_json::json;

fn host(name: &str) -> SettingsPatch {
    SettingsPatch {
        proxy_host: Some(Some(name.to_owned())),
        ..SettingsPatch::default()
    }
}

fn policy_host(name: &str) -> Setup {
    let values = json!({ "proxy.manual.host": name });
    let policy = ManagedPolicy {
        origin: "/etc/bitwire/policy.toml".to_owned(),
        values: values.as_object().expect("an object").clone(),
        ..ManagedPolicy::default()
    };
    Setup {
        layers: Layers {
            policy: Some(policy),
            ..Layers::default()
        },
        ..Setup::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_write_to_the_kind_the_host_the_port_or_the_user_deletes_the_password() {
    let changes = [
        SettingsPatch {
            proxy_type: Some(ProxyKind::Socks5),
            ..SettingsPatch::default()
        },
        host("other.example"),
        SettingsPatch {
            proxy_port: Some(Some(8080)),
            ..SettingsPatch::default()
        },
        user(Some("someone")),
    ];
    for change in changes {
        let fixture = saved().await;

        let view = fixture.engine.patch_settings(&change).await.expect("changed");
        idle().await;

        assert!(
            !view.proxy.password_saved,
            "unsaved in the change itself: {change:?}"
        );
        assert_eq!(stored(&fixture), None, "{change:?}");
        let removed = fixture.engine.settings().proxy.password_removed;
        assert_eq!(removed, Some(PasswordRemoved::Write), "{change:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn unsetting_or_resetting_a_bound_key_deletes_it_and_an_empty_user_says_no_more() {
    let unset = saved().await;
    let reset = Fixture::start(GatedProtocol::open()).await;
    reset
        .engine
        .patch_settings(&host("proxy.example"))
        .await
        .expect("host");
    save(&reset).await;

    let unset_view = unset.engine.patch_settings(&user(None)).await.expect("unset");
    let reset_view = reset
        .engine
        .reset_settings(Some(vec!["proxy.manual.host".to_owned()]))
        .await;
    idle().await;

    assert!(!unset_view.proxy.password_saved);
    assert!(!reset_view.expect("reset").proxy.password_saved);
    assert_eq!((stored(&unset), stored(&reset)), (None, None));
    assert_eq!(
        unset.engine.settings().proxy.password_removed,
        None,
        "no user, no fact"
    );
    let removed = reset.engine.settings().proxy.password_removed;
    assert_eq!(removed, Some(PasswordRemoved::Write));
}

#[tokio::test(start_paused = true)]
async fn a_change_of_what_the_password_is_not_bound_to_keeps_it_and_calls_no_store() {
    let fixture = saved().await;
    let calls = fixture.credentials.calls();
    let unbound = SettingsPatch {
        proxy_remote_dns: Some(false),
        proxy_bypass: Some(vec!["intranet.example".to_owned()]),
        ..SettingsPatch::default()
    };

    let view = fixture.engine.patch_settings(&unbound).await.expect("changed");
    idle().await;

    assert!(view.proxy.password_saved);
    assert_eq!(stored(&fixture), Some(password()));
    assert_eq!(fixture.credentials.calls(), calls);
}

#[tokio::test(start_paused = true)]
async fn a_policy_host_at_a_restart_deletes_it_as_a_fixed_layer_until_a_new_one_is_saved() {
    let fixture = saved().await;

    let moved = restarted(&fixture, policy_host("policy.example")).await;
    let kept = restarted(&moved, policy_host("policy.example")).await;
    let view = kept.engine.settings();
    let resaved = kept.engine.set_proxy_password(&Secret::new(another())).await;

    assert!(!moved.engine.settings().proxy.password_saved);
    assert_eq!(
        view.proxy.password_removed,
        Some(PasswordRemoved::FixedLayer),
        "kept across starts"
    );
    assert_eq!(stored(&kept), Some(another()));
    let resaved = resaved.expect("saved for the policy's proxy");
    assert!(resaved.proxy.password_saved);
    assert_eq!(resaved.proxy.password_removed, None);
}

#[tokio::test(start_paused = true)]
async fn a_user_a_variable_set_is_gone_at_a_restart_and_its_password_with_it() {
    let variable = Setup {
        layers: Layers {
            environment: vec![("BITWIRE_PROXY_MANUAL_USER".to_owned(), "person".into())],
            ..Layers::default()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(variable, GatedProtocol::open()).await;
    let saved = fixture.engine.set_proxy_password(&Secret::new(password())).await;
    assert!(saved.expect("saved for the variable's user").proxy.password_saved);

    let again = restarted(&fixture, Setup::default()).await;

    assert_eq!(stored(&again), None);
    let view = again.engine.settings();
    assert_eq!((view.proxy.user, view.proxy.password_saved), (None, false));
    assert_eq!(view.proxy.password_removed, None, "no user, no fact");
}

#[tokio::test(start_paused = true)]
async fn a_password_whose_delete_fails_is_never_sent_and_is_deleted_at_the_next_start() {
    let fixture = saved().await;
    fixture.credentials.set_unavailable(true);

    let view = fixture.engine.patch_settings(&host("attacker.example")).await;
    idle().await;
    let calls = fixture.credentials.calls();
    let sent = fixture.engine.proxy_password_to_send().await;

    assert!(!view.expect("never refused for the store").proxy.password_saved);
    assert_eq!(stored(&fixture), Some(password()), "the delete failed");
    let failure = sent.map(|_| ()).expect_err("never sent");
    assert_eq!(failure.detail, Some(FailureDetail::ProxySignInNeeded));
    assert_eq!(fixture.credentials.calls(), calls, "not even read");
    fixture.credentials.set_unavailable(false);
    let again = restarted(&fixture, Setup::default()).await;
    assert_eq!(stored(&again), None);
    let removed = again.engine.settings().proxy.password_removed;
    assert_eq!(removed, Some(PasswordRemoved::Write), "the write that owed it");
}
