//! Fuzz target bodies for the HTTP header parsers in `headers.rs`.
//! Each check calls the parser the adapter itself uses, so a crash here
//! is a crash there. The input is a single header value; every parser
//! runs on it, and each invariant is checked only when its parser yields.

use std::time::UNIX_EPOCH;

use bw_core::filename::sanitize;
use bw_core::validator::Validator;

use crate::headers::{content_length, content_range, disposition_name, http_date, link_targets, retry_after};

pub type Target = fn(&[u8]);

pub const TARGETS: &[(&str, Target)] = &[("http_headers", http_headers)];

pub fn http_headers(data: &[u8]) {
    let Ok(value) = std::str::from_utf8(data) else {
        return;
    };
    let _ = content_range(value);
    let _ = content_length(value);
    let _ = http_date(value);
    let _ = retry_after(value, UNIX_EPOCH);
    let _ = link_targets(value);
    if let Some(Validator::StrongEtag(tag)) = Validator::for_resume(Some(value), None) {
        assert_eq!(tag, value.trim(), "ETag was altered");
        assert!(!tag.starts_with("W/"), "weak ETag accepted as strong");
    }
    if let Some(name) = disposition_name(value) {
        assert!(!name.is_empty(), "empty filename yielded");
        let cleaned = sanitize(&name);
        assert!(
            !cleaned.is_empty() && cleaned.len() <= 255,
            "sanitized filename {cleaned:?} out of bounds"
        );
        assert!(!cleaned.contains(['/', '\\']), "separator in {cleaned:?}");
        assert!(!cleaned.chars().any(char::is_control), "control in {cleaned:?}");
        assert!(
            !cleaned.ends_with(['.', ' ']),
            "trailing dot or space in {cleaned:?}"
        );
        assert_eq!(sanitize(&cleaned), cleaned, "sanitize is not a fixed point");
    }
}
