//! What a job's request context may hold (F-2.6), and that a refusal or a
//! printed request never shows a secret.

use bw_core::api::add::AddParams;
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::{RequestField, check, referrer};
use serde_json::json;

const SECRET: &str = "hunter2";

fn with_header(name: &str, value: &str) -> RequestContext {
    RequestContext {
        headers: vec![(name.to_owned(), Secret::new(value))],
        ..RequestContext::default()
    }
}

fn refused_field(context: &RequestContext) -> RequestField {
    let refusal = check(context).expect_err("refused");
    assert!(!refusal.reason.contains(SECRET), "{}", refusal.reason);
    refusal.field
}

#[test]
fn a_context_a_browser_would_send_passes() {
    let context = RequestContext {
        cookies: Some(Secret::new("session=abc; theme=dark")),
        headers: vec![
            ("Authorization".to_owned(), Secret::new("Bearer abc")),
            ("X-Empty".to_owned(), Secret::new("")),
        ],
        user_agent: Some("Mozilla/5.0 (X11; Linux x86_64)".to_owned()),
        referrer: Some(referrer("https://example.com/page").expect("referrer")),
        ..RequestContext::default()
    };

    assert_eq!(check(&context), Ok(()));
}

#[test]
fn headers_bitwire_sets_or_that_have_an_option_are_refused() {
    for name in [
        "Range",
        "host",
        "Accept-Encoding",
        "Cookie",
        "User-Agent",
        "REFERER",
    ] {
        assert_eq!(
            refused_field(&with_header(name, SECRET)),
            RequestField::Headers,
            "{name}"
        );
    }
    let refusal = check(&with_header("Cookie", SECRET)).expect_err("refused");
    assert!(refusal.reason.contains("cookies option"), "{}", refusal.reason);
}

#[test]
fn a_header_name_that_is_not_a_token_is_refused_without_quoting_it() {
    let pasted = format!("Authorization: Bearer {SECRET}");

    assert_eq!(refused_field(&with_header(&pasted, "x")), RequestField::Headers);
    assert_eq!(refused_field(&with_header("", "x")), RequestField::Headers);
}

#[test]
fn values_with_line_breaks_or_non_ascii_are_refused_without_quoting_them() {
    let split = format!("{SECRET}\r\nX-Injected: 1");
    let accented = format!("{SECRET}é");

    assert_eq!(
        refused_field(&with_header("X-Token", &split)),
        RequestField::Headers
    );
    assert_eq!(
        refused_field(&with_header("X-Token", &accented)),
        RequestField::Headers
    );
    let cookies = RequestContext {
        cookies: Some(Secret::new(format!("session={SECRET}\n"))),
        ..RequestContext::default()
    };
    assert_eq!(refused_field(&cookies), RequestField::Cookies);
    let blank_agent = RequestContext {
        user_agent: Some("  ".to_owned()),
        ..RequestContext::default()
    };
    assert_eq!(refused_field(&blank_agent), RequestField::UserAgent);
}

#[test]
fn a_referrer_is_a_plain_web_url_without_its_fragment() {
    let kept = referrer(" https://example.com/page?q=1#section ").expect("referrer");
    assert_eq!(kept.as_str(), "https://example.com/page?q=1");

    for refused in [
        "not a url",
        "ftp://example.com/",
        "https://user:pass@example.com/",
    ] {
        let refusal = referrer(refused).expect_err(refused);
        assert_eq!(refusal.field, RequestField::Referrer, "{refused}");
    }
}

#[test]
fn printed_add_params_hide_cookies_and_header_values() {
    let params: AddParams = serde_json::from_value(json!({
        "inputs": ["https://example.com/file.bin"],
        "options": {
            "cookies": format!("session={SECRET}"),
            "headers": [{ "name": "Authorization", "value": format!("Bearer {SECRET}") }],
        },
    }))
    .expect("params");

    let printed = format!("{params:?}");

    assert!(!printed.contains(SECRET), "{printed}");
    assert!(printed.contains("Authorization"), "{printed}");
}
