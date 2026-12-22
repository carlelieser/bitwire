//! Checks on one option's value: its length and the characters it holds.

use super::{MAX_VALUE_BYTES, RequestField, RequestRefusal};

pub(super) fn check_filled(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    if value.trim().is_empty() {
        return Err(RequestRefusal::new(field, format!("{what} must not be empty")));
    }
    check_printable(field, what, value)
}

pub(super) fn check_length(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    if value.len() <= MAX_VALUE_BYTES {
        return Ok(());
    }
    let reason = format!("{what} may hold at most {} KiB", MAX_VALUE_BYTES / 1024);
    Err(RequestRefusal::new(field, reason))
}

pub(super) fn check_printable(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    check_length(field, what, value)?;
    if value.bytes().all(is_printable) {
        return Ok(());
    }
    Err(RequestRefusal::new(
        field,
        format!("{what} may hold only printable ASCII characters"),
    ))
}

fn is_printable(byte: u8) -> bool {
    byte == b'\t' || (0x20..=0x7e).contains(&byte)
}

/// A `tchar` of RFC 9110 §5.6.2.
pub(super) fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}
