//! `bitwire config` against an engine of an earlier build, whose settings
//! lack a key added since (ARCHITECTURE §15, Updates: clients of a
//! different version keep working).

use std::sync::Arc;

use bw_core::api::ErrorKind;
use serde_json::Value;

use crate::support::settings_fake::{ADDED_SINCE, answering, earlier_settings, refusal, run_against};
use crate::support::{Ran, pairs};

/// Runs `bitwire args` against a fake that answers `settings.get` with
/// the earlier engine's settings.
async fn against_earlier(args: &[&str]) -> Ran {
    run_against(answering(earlier_settings().await), args).await
}

#[tokio::test]
async fn get_reads_a_setting_the_earlier_engine_has() {
    let ran = against_earlier(&["config", "get", "connections.per_job"]).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "8\n", ""));
}

#[tokio::test]
async fn show_prints_the_settings_the_earlier_engine_has() {
    let ran = against_earlier(&["config", "show"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let shown = pairs(&ran.out);
    assert_eq!(shown["connections.per_job"], "8");
    assert!(!shown.contains_key(ADDED_SINCE), "{}", ran.out);
}

#[tokio::test]
async fn json_is_the_earlier_engine_s_answer_as_it_sent_it() {
    let settings = earlier_settings().await;

    let ran = run_against(answering(settings.clone()), &["config", "show", "--json"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("one JSON document");
    assert_eq!(document, settings);
}

#[tokio::test]
async fn get_of_the_key_the_earlier_engine_lacks_says_so() {
    let ran = against_earlier(&["config", "get", ADDED_SINCE]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(ran.err, MISSING);
}

const MISSING: &str = "error: the running engine has no setting welcome.version\n\
    hint: the engine is from an earlier build than this bitwire; restart Bitwire so both are the same version.\n";

/// Runs `bitwire args` against the earlier engine, which refuses `method`
/// as `kind` with `reason` and answers `settings.get` with its settings.
async fn refused_by_earlier(
    method: &'static str,
    (kind, reason): (ErrorKind, &'static str),
    args: &[&str],
) -> Ran {
    let settings = earlier_settings().await;
    let answer = Arc::new(move |request: &bw_core::api::Request| {
        if request.method == method {
            return refusal(request, kind, reason);
        }
        bw_core::api::Response::success(request.id.clone(), settings.clone())
    });
    run_against(answer, args).await
}

// The engine's own refusal of a key it lacks (bw-app `Settings::reset`).
const NOT_A_SETTING: (ErrorKind, &str) = (ErrorKind::InvalidInput, "welcome.version is not a setting");

#[tokio::test]
async fn set_of_the_key_the_earlier_engine_lacks_says_so() {
    let ran = refused_by_earlier(
        "settings.patch",
        NOT_A_SETTING,
        &["config", "set", ADDED_SINCE, "1"],
    )
    .await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (1, "", MISSING));
}

// How an engine from before `welcome.version` refuses a patch of a field
// its params lack.
#[tokio::test]
async fn set_refused_as_params_the_earlier_engine_does_not_take_says_so() {
    let refused = (ErrorKind::InvalidParams, "`welcome.version` is not valid");

    let ran = refused_by_earlier("settings.patch", refused, &["config", "set", ADDED_SINCE, "1"]).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (1, "", MISSING));
}

#[tokio::test]
async fn reset_of_the_key_the_earlier_engine_lacks_says_so() {
    let ran = refused_by_earlier("settings.reset", NOT_A_SETTING, &["config", "reset", ADDED_SINCE]).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (1, "", MISSING));
}
