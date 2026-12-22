//! What a job keeps of its probe's response: values only of headers that
//! are not known to carry a secret, and a bounded amount of them.

use bw_core::response::{MAX_HEADERS, MAX_NAME_BYTES, MAX_VALUE_BYTES, ProbeResponse};

fn capture(headers: &[(&str, &[u8])]) -> ProbeResponse {
    ProbeResponse::capture(206, headers.iter().copied())
}

#[test]
fn only_the_values_of_open_headers_are_kept() {
    let response = capture(&[
        ("Content-Type", b"text/plain"),
        ("Set-Cookie", b"session=s3cret"),
        ("WWW-Authenticate", b"Bearer realm=\"x\", error_uri=\"s3cret\""),
        ("Location", b"https://example.com/?token=s3cret"),
        ("X-Echo", b"Bearer s3cret"),
    ]);

    let shown: Vec<(&str, Option<&str>)> = response
        .headers
        .iter()
        .map(|header| (header.name.as_str(), header.value.as_deref()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Content-Type", Some("text/plain")),
            ("Set-Cookie", None),
            ("WWW-Authenticate", None),
            ("Location", None),
            ("X-Echo", None),
        ]
    );
    assert!(!serde_json::to_string(&response).expect("json").contains("s3cret"));
}

#[test]
fn headers_past_the_cap_are_counted_not_listed() {
    let names: Vec<String> = (0..MAX_HEADERS + 3).map(|index| format!("x-{index}")).collect();
    let headers: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), &b"1"[..])).collect();

    let response = capture(&headers);

    assert_eq!(
        (response.headers.len(), response.omitted_headers),
        (MAX_HEADERS, 3)
    );
}

#[test]
fn a_header_with_a_name_too_long_is_counted_not_listed() {
    let name = "x".repeat(MAX_NAME_BYTES + 1);

    let response = capture(&[(&name, b"1"), ("etag", b"\"v1\"")]);

    assert_eq!((response.headers.len(), response.omitted_headers), (1, 1));
}

#[test]
fn a_long_value_is_cut_on_a_character_and_flagged() {
    let value = "é".repeat(MAX_VALUE_BYTES);

    let response = capture(&[("content-disposition", value.as_bytes())]);

    let header = &response.headers[0];
    let kept = header.value.as_deref().expect("a value");
    assert!(header.is_value_cut);
    assert_eq!(kept.len(), MAX_VALUE_BYTES);
    assert!(value.starts_with(kept));
}

#[test]
fn a_value_that_is_not_text_is_withheld() {
    let response = capture(&[("etag", &[0xff, 0xfe])]);

    assert_eq!(response.headers[0].value, None);
}

#[test]
fn a_flood_of_one_name_cannot_push_the_headers_that_matter_past_the_cap() {
    let mut headers: Vec<(&str, &[u8])> = vec![("set-cookie", b"session=s3cret"); 70];
    headers.push(("content-range", b"bytes 0-0/10"));

    let response = capture(&headers);

    let names: Vec<&str> = response
        .headers
        .iter()
        .map(|header| header.name.as_str())
        .collect();
    assert_eq!(names, ["content-range", "set-cookie"]);
    assert_eq!(response.headers[0].value.as_deref(), Some("bytes 0-0/10"));
    assert_eq!(response.headers[1].count, Some(70));
    assert_eq!(response.headers[0].count, None);
    assert_eq!(response.omitted_headers, 0);
}

#[test]
fn listed_headers_come_before_the_rest_when_the_cap_cuts() {
    let names: Vec<String> = (0..MAX_HEADERS).map(|index| format!("x-{index}")).collect();
    let mut headers: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), &b"1"[..])).collect();
    headers.push(("etag", b"\"v1\""));

    let response = capture(&headers);

    assert_eq!(response.headers[0].name, "etag");
    assert_eq!(
        (response.headers.len(), response.omitted_headers),
        (MAX_HEADERS, 1)
    );
}
