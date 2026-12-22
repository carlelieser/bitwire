//! What a job's request context may hold (F-2.6), and that a refusal or a
//! printed request never shows a secret.

use bw_core::api::add::AddParams;
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::{MAX_HEADERS, MAX_TOTAL_BYTES, MAX_VALUE_BYTES, RequestField, check, referrer};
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
fn conditional_headers_that_could_withhold_the_file_are_refused() {
    for name in [
        "If-None-Match",
        "if-modified-since",
        "If-Match",
        "If-Unmodified-Since",
        "Expect",
        "If-Range",
    ] {
        assert_eq!(
            refused_field(&with_header(name, "\"etag\"")),
            RequestField::Headers,
            "{name}"
        );
    }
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
fn printed_add_params_and_contexts_hide_cookies_header_values_and_the_referrer() {
    let page = format!("https://example.com/{SECRET}");
    let params: AddParams = serde_json::from_value(json!({
        "inputs": ["https://example.com/file.bin"],
        "options": {
            "cookies": format!("session={SECRET}"),
            "headers": [{ "name": "Authorization", "value": format!("Bearer {SECRET}") }],
            "referrer": page,
        },
    }))
    .expect("params");
    let context = RequestContext {
        referrer: Some(referrer(&page).expect("referrer")),
        ..with_header("Authorization", SECRET)
    };

    for printed in [format!("{params:?}"), format!("{context:?}")] {
        assert!(!printed.contains(SECRET), "{printed}");
        assert!(printed.contains("Authorization"), "{printed}");
    }
}

fn headers(count: usize, value_bytes: usize) -> RequestContext {
    let value = "a".repeat(value_bytes);
    RequestContext {
        headers: (0..count)
            .map(|index| (format!("X-{index}"), Secret::new(value.as_str())))
            .collect(),
        ..RequestContext::default()
    }
}

#[test]
fn a_value_over_eight_kib_is_refused_with_its_field() {
    let long = "a".repeat(MAX_VALUE_BYTES + 1);
    let at_limit = "a".repeat(MAX_VALUE_BYTES);

    assert_eq!(check(&with_header("X-Token", &at_limit)), Ok(()));
    assert_eq!(
        refused_field(&with_header("X-Token", &long)),
        RequestField::Headers
    );
    let cookies = RequestContext {
        cookies: Some(Secret::new(long.as_str())),
        ..RequestContext::default()
    };
    assert_eq!(refused_field(&cookies), RequestField::Cookies);
    let user_agent = RequestContext {
        user_agent: Some(long.clone()),
        ..RequestContext::default()
    };
    assert_eq!(refused_field(&user_agent), RequestField::UserAgent);
    let refusal = referrer(&format!("https://example.com/{long}")).expect_err("too long");
    assert_eq!(refusal.field, RequestField::Referrer);
}

#[test]
fn more_than_sixty_four_headers_or_kib_in_all_are_refused() {
    assert_eq!(check(&headers(MAX_HEADERS, 10)), Ok(()));
    assert_eq!(
        refused_field(&headers(MAX_HEADERS + 1, 10)),
        RequestField::Headers
    );

    let per_header = MAX_TOTAL_BYTES / 8;
    assert_eq!(check(&headers(7, per_header)), Ok(()));
    let refusal = check(&headers(9, per_header)).expect_err("over the total");
    assert_eq!(refusal.field, RequestField::Headers);
    assert!(refusal.reason.contains("64 KiB"), "{}", refusal.reason);
}

#[test]
fn a_refusal_says_where_the_refused_value_is() {
    let headers = |second: (&str, &str)| RequestContext {
        headers: vec![
            ("X-Fine".to_owned(), Secret::new("ok")),
            (second.0.to_owned(), Secret::new(second.1)),
        ],
        ..RequestContext::default()
    };
    let path = |context: &RequestContext| check(context).expect_err("refused").path;

    assert_eq!(path(&headers(("Range", "bytes=0-"))), "headers[1].name");
    assert_eq!(path(&headers(("X-Token", "a\nb"))), "headers[1].value");
    let many = RequestContext {
        headers: vec![("X-A".to_owned(), Secret::new("1")); MAX_HEADERS + 1],
        ..RequestContext::default()
    };
    assert_eq!(path(&many), "headers");
    let refusal = check(&headers(("X-Token", "a\nb"))).expect_err("refused");
    assert_eq!(
        refusal.within("inputs[2].options").path,
        "inputs[2].options.headers[1].value"
    );
}
