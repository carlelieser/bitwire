//! What `config get` prints, `config set` takes back unchanged, for each
//! way a value is written; and the policy's left-out entries in words.

mod support;

use support::{Running, Setup};

/// One key of each kind: a number, a switch, text, a list, a speed,
/// no speed limit, and a list of tables.
const ONE_OF_EACH_KIND: &[&str] = &[
    "connections.per_job",
    "clipboard.enabled",
    "retry.cap",
    "limits.presets",
    "resume.on_remote_change",
    "limits.download",
    "categories.builtin",
];

#[tokio::test]
async fn what_get_prints_set_takes_back_unchanged() {
    let server = Running::start(Setup::default()).await;
    server
        .bitwire(&["config", "set", "tls.insecure_hosts", "a.example,b.example"])
        .await;

    for key in ONE_OF_EACH_KIND.iter().chain(&["tls.insecure_hosts"]) {
        let before = server.bitwire(&["config", "get", key]).await;
        let text = before.out.trim_end_matches('\n');

        let set = server.bitwire(&["config", "set", key, text]).await;

        assert_eq!((set.code, set.err.as_str()), (0, ""), "{key} = {text}");
        assert_eq!(set.out, before.out, "{key}");
        let source = server.bitwire(&["config", "get", key, "--json"]).await;
        assert!(
            source.out.contains(r#""source":{"layer":"stored"}"#),
            "{key}: {}",
            source.out
        );
    }
}

#[tokio::test]
async fn an_entry_that_disagrees_with_the_policy_is_named_as_left_out() {
    let server = Running::start(Setup {
        flags: &[("retry.base", "2m")],
        policy: Some("[retry]\ncap = \"1m\"\n"),
        ..Setup::default()
    })
    .await;

    let ran = server.bitwire(&["config", "show", "--effective"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out
            .contains("Left out: retry.base from flag, it conflicts with a value the policy fixes"),
        "{}",
        ran.out
    );
}
