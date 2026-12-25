//! What `bitwire` says of settings the engine's start left out because
//! they disagree, and of a write of one key of such a pair (#558).

use crate::support::{Ran, Running, Setup};
use bw_core::ports::StateWrite;

fn stored(key: &str, text: &str) -> StateWrite {
    StateWrite::PutSetting {
        key: key.to_owned(),
        value: text.to_owned(),
    }
}

async fn refusing_retry() -> Running {
    let writes = vec![stored("retry.base", "\"20m\""), stored("retry.cap", "\"10m\"")];
    Running::start_with(Setup::default(), writes).await
}

fn warning_lines(ran: &Ran) -> Vec<&str> {
    ran.err
        .lines()
        .filter(|line| line.starts_with("warning:") || line.starts_with("hint:"))
        .collect()
}

#[tokio::test]
async fn a_command_that_reads_the_settings_warns_once_of_a_pair_left_out() {
    let server = refusing_retry().await;

    let ran = server.bitwire(&["config", "get", "retry.base"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "1s\n"), "{ran:?}");
    let expected = [
        "warning: your saved retry.base and retry.cap don't fit together, so bitwire isn't using them",
        "hint: set one of them so they fit, for example with 'bitwire config set retry.base <value>'.",
    ];
    assert_eq!(warning_lines(&ran), expected);
}

#[tokio::test]
async fn quiet_hides_the_warning() {
    let server = refusing_retry().await;

    let ran = server.bitwire(&["-q", "config", "get", "retry.base"]).await;

    assert_eq!(ran.err, "", "{ran:?}");
}

#[tokio::test]
async fn a_base_past_the_saved_cap_is_refused_in_the_engines_words() {
    let server = refusing_retry().await;

    let ran = server.bitwire(&["config", "set", "retry.base", "25m"]).await;

    assert_eq!(ran.code, 2, "{ran:?}");
    let error = ran.err.lines().find(|line| line.starts_with("error:"));
    assert_eq!(
        error,
        Some("error: retry.base must not exceed retry.cap (10m from your settings)")
    );
}

#[tokio::test]
async fn a_base_that_fits_the_saved_cap_brings_the_pair_back_and_ends_the_warning() {
    let server = refusing_retry().await;

    let set = server.bitwire(&["config", "set", "retry.base", "7m"]).await;
    let get = server.bitwire(&["config", "get", "retry.cap"]).await;

    assert_eq!((set.code, set.out.as_str()), (0, "7m\n"), "{set:?}");
    assert_eq!((get.code, get.out.as_str()), (0, "10m\n"), "{get:?}");
    assert_eq!(warning_lines(&get), Vec::<&str>::new());
}

#[tokio::test]
async fn a_built_in_category_named_as_one_of_theirs_is_said_once_per_name() {
    let user = r#"[{"id":"a","name":"Video","extensions":[]},{"id":"b","name":"Audio","extensions":[]}]"#;
    let server = Running::start_with(Setup::default(), vec![stored("categories.user", user)]).await;

    let ran = server.bitwire(&["config", "get", "retry.base"]).await;

    let expected = [
        "warning: one of your categories is named Video, like a built-in category, so bitwire isn't using the built-in Video",
        "hint: rename yours to use both.",
        "warning: one of your categories is named Audio, like a built-in category, so bitwire isn't using the built-in Audio",
        "hint: rename yours to use both.",
    ];
    assert_eq!(warning_lines(&ran), expected);
}

#[tokio::test]
async fn a_key_left_out_beside_a_default_names_that_default_and_its_value() {
    let server = Running::start_with(
        Setup::default(),
        vec![stored("connections.stall_after", "\"40s\"")],
    )
    .await;

    let ran = server.bitwire(&["config", "get", "retry.base"]).await;

    let expected = [
        "warning: your saved connections.stall_after doesn't fit with connections.read_timeout (30s from the default), so bitwire isn't using it",
        "hint: set it so it fits, for example with 'bitwire config set connections.stall_after <value>'.",
    ];
    assert_eq!(warning_lines(&ran), expected);
}
