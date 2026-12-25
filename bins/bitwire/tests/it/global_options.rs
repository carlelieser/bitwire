//! The options every command takes: `-q`, `-v`, and `--color`.

use crate::support::{Running, Setup};

#[tokio::test]
async fn quiet_prints_errors_only() {
    let server = Running::start(Setup::default()).await;

    let done = server
        .bitwire(&["config", "set", "connections.per_job", "12", "-q"])
        .await;
    let json = server
        .bitwire(&["-q", "config", "get", "connections.per_job", "--json"])
        .await;
    let refused = server
        .bitwire(&["config", "set", "connections.per_job", "99", "--quiet"])
        .await;

    assert_eq!((done.code, done.out.as_str(), done.err.as_str()), (0, "", ""));
    assert_eq!((json.code, json.out.as_str()), (0, ""));
    assert_eq!(refused.code, 2);
    assert!(
        refused
            .err
            .starts_with("error: invalid value '99' for connections.per_job\n"),
        "{}",
        refused.err
    );
}

#[tokio::test]
async fn verbose_names_the_connection_and_each_request() {
    let server = Running::start(Setup::default()).await;

    let ran = server
        .bitwire(&["config", "get", "connections.per_job", "-v"])
        .await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "8\n"));
    let lines: Vec<&str> = ran.err.lines().collect();
    assert_eq!(lines.len(), 2, "{}", ran.err);
    let endpoint = match bw_rpc_client::location::endpoint(&server.data_dir()).expect("the record read") {
        bw_core::paths::Endpoint::Socket(path) => path.display().to_string(),
        bw_core::paths::Endpoint::Pipe(name) => name,
    };
    assert_eq!(lines[0], format!("bitwire: connected to {endpoint}"));
    let took = lines[1]
        .strip_prefix("bitwire: settings.get answered in ")
        .and_then(|rest| rest.strip_suffix(" ms"));
    assert!(
        took.is_some_and(|millis| millis.parse::<u64>().is_ok()),
        "{}",
        lines[1]
    );
}

#[tokio::test]
async fn quiet_with_verbose_and_an_unknown_color_are_usage_errors() {
    let server = Running::start(Setup::default()).await;

    let both = server.bitwire(&["config", "show", "-q", "-v"]).await;
    let color = server.bitwire(&["config", "show", "--color", "sometimes"]).await;
    let never = server
        .bitwire(&["config", "get", "connections.per_job", "--color", "never"])
        .await;

    assert_eq!((both.code, both.out.as_str()), (2, ""));
    assert_eq!((color.code, color.out.as_str()), (2, ""));
    assert_eq!((never.code, never.out.as_str()), (0, "8\n"));
}
