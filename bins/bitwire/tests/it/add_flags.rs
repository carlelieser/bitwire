use serde_json::{Value, json};

use crate::support::adding::DOWNLOADS;
use crate::support::changing::jobs;
use crate::support::library::{Held, night_queue};

const LINK: &str = "https://example.com/big.iso";
const SECOND: &str = "https://example.com/b.iso";

fn held() -> Held {
    Held::start(jobs(), 100)
}

fn sent(held: &Held) -> Value {
    held.seen.params_of("job.add").remove(0)
}

#[tokio::test]
async fn the_name_is_sent_with_its_link_and_printed() {
    let held = held();

    let ran = held.bitwire(&["add", LINK, "--name", "custom.iso"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(sent(&held)["inputs"][0]["name"], json!("custom.iso"));
    assert_eq!(
        ran.out,
        format!("Added 01KAAAAA  custom.iso → {DOWNLOADS}\n"),
        "{}",
        ran.err
    );
}

#[tokio::test]
async fn a_name_with_several_links_exits_2_before_the_engine_is_asked() {
    let held = held();

    let ran = held.bitwire(&["add", LINK, SECOND, "--name", "one.iso"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: --name is one file's, so it takes one link\n\
         hint: add each link with its own name in a command of its own.\n"
    );
    assert!(held.seen.params_of("job.add").is_empty());
}

#[tokio::test]
async fn the_headers_are_sent_in_the_order_given() {
    let held = held();

    held.bitwire(&[
        "add",
        LINK,
        "--header",
        "Authorization: Bearer token",
        "--header",
        "X-Trace: 7",
    ])
    .await;

    assert_eq!(
        sent(&held)["options"]["headers"],
        json!([
            { "name": "Authorization", "value": "Bearer token" },
            { "name": "X-Trace", "value": "7" },
        ])
    );
}

#[tokio::test]
async fn a_header_splits_at_its_first_colon_and_its_ends_are_trimmed() {
    let held = held();

    held.bitwire(&["add", LINK, "--header", "X-Data : a: b "]).await;

    assert_eq!(
        sent(&held)["options"]["headers"],
        json!([{ "name": "X-Data", "value": "a: b" }])
    );
}

#[tokio::test]
async fn a_header_without_a_name_and_value_exits_2() {
    let held = held();

    let colonless = held.bitwire(&["add", LINK, "--header", "Authorization"]).await;
    let unnamed = held.bitwire(&["add", LINK, "--header", ": token"]).await;

    for ran in [colonless, unnamed] {
        assert_eq!((ran.code, ran.out.as_str()), (2, ""));
        assert_eq!(
            ran.err,
            "error: --header takes a name and a value, as 'Name: value'\n"
        );
    }
    assert!(held.seen.params_of("job.add").is_empty());
}

#[tokio::test]
async fn the_headers_with_their_own_options_are_refused() {
    for (header, message) in [
        (
            "Cookie: session=abc",
            "error: --header Cookie has its own option\n",
        ),
        ("cookie: x", "error: --header cookie has its own option\n"),
        (
            "User-Agent: Bitwire/1",
            "error: --header User-Agent is set with --user\n",
        ),
        (
            "Referer: https://a.example",
            "error: --header Referer has its own option\n",
        ),
    ] {
        let held = held();
        let ran = held.bitwire(&["add", LINK, "--header", header]).await;
        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{header}");
        assert_eq!(ran.err, message);
        assert!(held.seen.params_of("job.add").is_empty());
    }
}

#[tokio::test]
async fn the_user_agent_is_sent() {
    let held = held();

    held.bitwire(&["add", LINK, "--user", "Bitwire/1 (test)"]).await;

    assert_eq!(sent(&held)["options"]["userAgent"], json!("Bitwire/1 (test)"));
}

#[tokio::test]
async fn paused_sends_start_paused_and_alone_sends_no_start() {
    let held = held();

    held.bitwire(&["add", LINK, "--paused"]).await;
    held.bitwire(&["add", SECOND]).await;

    let calls = held.seen.params_of("job.add");
    assert_eq!(calls[0]["options"]["start"], json!("paused"));
    assert!(calls[1]["options"].get("start").is_none());
}

#[tokio::test]
async fn private_sends_private_and_alone_sends_none() {
    let held = held();

    held.bitwire(&["add", LINK, "--private"]).await;
    held.bitwire(&["add", SECOND]).await;

    let calls = held.seen.params_of("job.add");
    assert_eq!(calls[0]["options"]["private"], json!(true));
    assert!(calls[1]["options"].get("private").is_none());
}

#[tokio::test]
async fn the_flags_go_together_in_one_call() {
    let held = held();

    let ran = held
        .bitwire(&[
            "add",
            LINK,
            "--name",
            "custom.iso",
            "--header",
            "Authorization: Bearer token",
            "--user",
            "Bitwire/1",
            "--paused",
            "--queue",
            "Night",
            "--dir",
            "/tmp/iso",
        ])
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let sent = sent(&held);
    assert_eq!(
        sent["options"],
        json!({
            "directory": "/tmp/iso",
            "queue": night_queue(),
            "headers": [{ "name": "Authorization", "value": "Bearer token" }],
            "userAgent": "Bitwire/1",
            "start": "paused",
        })
    );
    assert_eq!(sent["inputs"][0]["name"], json!("custom.iso"));
}
