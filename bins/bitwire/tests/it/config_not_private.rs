//! A settings file others may read that the engine couldn't make private
//! (P-139): `bitwire config` warns of it once on stderr, naming the file in
//! full and the engine's reason, and `-q` hides it.

use serde_json::{Value, json};

use crate::support::settings_fake::{answering, run_against, this_build_settings};

const FILE: &str = "/home/me/.config/bitwire/config.toml";

async fn settings_warning(warning: Value) -> Value {
    let mut view = this_build_settings().await;
    view["startWarnings"] = json!([warning]);
    view
}

#[tokio::test]
async fn the_settings_file_others_may_read_is_warned_of_once_with_its_reason() {
    let view = settings_warning(
        json!({ "kind": "config_not_private", "path": FILE, "reason": "permission denied" }),
    )
    .await;

    let ran = run_against(answering(view), &["config", "get", "connections.per_job"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.err,
        format!(
            "warning: other people on this computer can read bitwire's settings file, {FILE}, and bitwire couldn't make it private: permission denied\nhint: have its permissions set so only your account can read it.\n"
        )
    );
}

#[tokio::test]
async fn with_no_reason_the_warning_ends_at_private() {
    let view = settings_warning(json!({ "kind": "config_not_private", "path": FILE })).await;

    let ran = run_against(answering(view), &["config", "show"]).await;

    assert_eq!(
        ran.err.lines().next(),
        Some(
            format!("warning: other people on this computer can read bitwire's settings file, {FILE}, and bitwire couldn't make it private")
                .as_str()
        )
    );
}

#[tokio::test]
async fn quiet_hides_the_warning() {
    let view = settings_warning(
        json!({ "kind": "config_not_private", "path": FILE, "reason": "permission denied" }),
    )
    .await;

    let ran = run_against(answering(view), &["-q", "config", "get", "connections.per_job"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
}
