//! `bitwire config set` and `reset`, and what the CLI says of a refusal.

mod support;

use serde_json::{Value, json};
use support::{Running, Setup, schema};

fn refusal(key_and_value: (&str, &str), ran: &support::Ran) -> String {
    let (key, value) = key_and_value;
    assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{ran:?}");
    let (error, hint) = ran.err.split_once('\n').expect("two lines");
    assert_eq!(error, format!("error: invalid value '{value}' for {key}"));
    hint.strip_prefix("hint: ")
        .and_then(|hint| hint.strip_suffix('\n'))
        .expect("a hint")
        .to_owned()
}

#[tokio::test]
async fn set_changes_one_setting_and_keeps_it() {
    let server = Running::start(Setup::default()).await;

    let numeric = server
        .bitwire(&["config", "set", "connections.per_job", "12"])
        .await;
    let list = server
        .bitwire(&["config", "set", "tls.insecure_hosts", "b.example, a.example"])
        .await;
    let rate = server.bitwire(&["config", "set", "limits.download", "5MB"]).await;
    let read_back = server
        .bitwire(&["config", "get", "connections.per_job", "--json"])
        .await;

    assert_eq!((numeric.code, numeric.out.as_str()), (0, "12\n"));
    assert_eq!(list.out, "a.example,b.example\n");
    assert_eq!(rate.out, "5MB\n");
    let document: Value = serde_json::from_str(&read_back.out).expect("one JSON document");
    assert_eq!(document["value"], 12);
    assert_eq!(document["source"], json!({ "layer": "stored" }));
    let cleared = server
        .bitwire(&["config", "set", "limits.download", "unlimited"])
        .await;
    assert_eq!(cleared.out, "unlimited\n");
}

#[tokio::test]
async fn a_value_that_is_not_of_the_kind_is_refused_before_the_engine_sees_it() {
    let server = Running::start(Setup::default()).await;

    let number = server
        .bitwire(&["config", "set", "connections.per_job", "many"])
        .await;
    let switch = server
        .bitwire(&["config", "set", "clipboard.enabled", "yes"])
        .await;
    let tables = server.bitwire(&["config", "set", "categories.user", "[{"]).await;

    assert_eq!(
        refusal(("connections.per_job", "many"), &number),
        "expected a whole number"
    );
    assert_eq!(
        refusal(("clipboard.enabled", "yes"), &switch),
        "expected true or false"
    );
    assert!(
        tables
            .err
            .starts_with("error: invalid value for categories.user\nhint: expected JSON\n")
    );
    assert_eq!(tables.code, 2);
}

#[tokio::test]
async fn a_value_the_engine_refuses_is_worded_from_its_typed_data() {
    let server = Running::start(Setup::default()).await;

    let range = server
        .bitwire(&["config", "set", "connections.per_job", "99"])
        .await;
    let not_a_rate = server
        .bitwire(&["config", "set", "limits.download", "fast"])
        .await;
    let out_of_range = server.bitwire(&["config", "set", "limits.download", "1B"]).await;
    let presets = "1KB,2KB,3KB,4KB,5KB,6KB,7KB,8KB,9KB";
    let too_many = server
        .bitwire(&["config", "set", "limits.presets", presets])
        .await;
    let choice = server
        .bitwire(&["config", "set", "resume.on_remote_change", "x"])
        .await;
    let size = server
        .bitwire(&["config", "set", "connections.min_segment", "1KiB"])
        .await;
    let duration = server.bitwire(&["config", "set", "retry.base", "soon"]).await;
    let category = r#"[{"id":"Bad Id","name":"Mine"}]"#;
    let path = server
        .bitwire(&["config", "set", "categories.user", category])
        .await;

    assert_eq!(
        refusal(("connections.per_job", "99"), &range),
        "expected a whole number from 1 to 32"
    );
    assert_eq!(
        refusal(("resume.on_remote_change", "x"), &choice),
        "expected one of restart, fail, trust"
    );
    assert_eq!(
        refusal(("connections.min_segment", "1KiB"), &size),
        "expected a size from 256KiB to 16MiB, such as 1MiB"
    );
    assert_eq!(
        refusal(("retry.base", "soon"), &duration),
        "expected a duration from 100ms to 1h, such as 30s"
    );
    assert_eq!(
        refusal(("limits.download", "fast"), &not_a_rate),
        "expected a size per second such as 5MB or 500KB, or unlimited"
    );
    assert_eq!(
        refusal(("limits.download", "1B"), &out_of_range),
        "expected from 1KB to 100GB per second, such as 5MB"
    );
    assert_eq!(too_many.code, 2);
    assert!(
        too_many.err.ends_with("hint: expected at most 8 speeds\n"),
        "{}",
        too_many.err
    );
    assert!(
        path.err
            .starts_with("error: invalid value for categories.user\nhint: categories.user[0]"),
        "{}",
        path.err
    );
    let unchanged = server.bitwire(&["config", "get", "connections.per_job"]).await;
    assert_eq!(unchanged.out, "8\n");
}

#[tokio::test]
async fn a_key_another_layer_fixes_names_who_fixed_it() {
    let server = Running::start(Setup::every_layer()).await;

    let policy = server
        .bitwire(&["config", "set", "connections.per_job", "2"])
        .await;
    let variable = server
        .bitwire(&["config", "set", "connections.global", "10"])
        .await;
    let flag = server
        .bitwire(&["config", "set", "connections.per_host", "10"])
        .await;
    let reset = server.bitwire(&["config", "reset", "connections.per_job"]).await;

    let policy_file = server.policy_file();
    let fixed = format!("error: connections.per_job is fixed by the managed policy {policy_file}\n");
    assert_eq!(policy.code, 1);
    assert_eq!(
        policy.err,
        format!("{fixed}hint: ask your administrator to change the policy.\n")
    );
    assert_eq!(reset.err, policy.err);
    assert_eq!(
        variable.err,
        "error: connections.global is fixed by the environment variable BITWIRE_CONNECTIONS_GLOBAL\n\
         hint: start the engine without it to change this setting.\n"
    );
    assert_eq!(
        flag.err,
        "error: connections.per_host is fixed by the engine's --set flag\n\
         hint: start the engine without it to change this setting.\n"
    );
}

#[tokio::test]
async fn reset_with_keys_puts_them_back_and_prints_what_is_in_effect() {
    let server = Running::start(Setup::default()).await;
    server
        .bitwire(&["config", "set", "connections.per_job", "12"])
        .await;
    server.bitwire(&["config", "set", "retry.cap", "20m"]).await;

    let ran = server
        .bitwire(&["config", "reset", "connections.per_job", "retry.cap"])
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.out, "connections.per_job = 8\nretry.cap           = 5m\n");
}

#[tokio::test]
async fn reset_with_no_key_keeps_the_category_lists() {
    let server = Running::start(Setup::default()).await;
    let mine = r#"[{"id":"mine","name":"Mine","extensions":["xyz"]}]"#;
    server.bitwire(&["config", "set", "categories.user", mine]).await;
    server
        .bitwire(&["config", "set", "connections.per_job", "12"])
        .await;

    let ran = server.bitwire(&["config", "reset", "--json"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("one JSON document");
    assert_eq!(
        schema::violations_of_result("settings.reset", &document),
        Vec::<String>::new()
    );
    assert_eq!(document["connections.per_job"], 8);
    assert_eq!(document["categories.user"][0]["id"], "mine");
    assert_eq!(
        document["sources"]["categories.user"],
        json!({ "layer": "stored" })
    );
    let text = server.bitwire(&["config", "reset"]).await;
    assert_eq!(text.out, "Reset every setting except the category lists.\n");
    let named = server.bitwire(&["config", "reset", "categories.user"]).await;
    assert_eq!(named.out, "categories.user = []\n");
}

#[tokio::test]
async fn reset_with_no_key_names_what_another_layer_fixes() {
    let server = Running::start(Setup::every_layer()).await;
    server.bitwire(&["config", "set", "retry.base", "2s"]).await;
    server.bitwire(&["config", "set", "retry.cap", "20m"]).await;

    let ran = server.bitwire(&["config", "reset"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let policy = server.policy_file();
    assert_eq!(
        ran.out,
        format!(
            "Reset every setting except the category lists and these, which another layer fixes:\n\
             connections.per_job  = 6  (policy: {policy})\n\
             connections.per_host = 20  (flag: --set)\n\
             connections.global   = 100  (environment: BITWIRE_CONNECTIONS_GLOBAL)\n"
        )
    );
    let after = support::pairs(&server.bitwire(&["config", "show"]).await.out);
    assert_eq!(
        (after["retry.base"].as_str(), after["retry.cap"].as_str()),
        (Some("1s"), Some("10m"))
    );
}
