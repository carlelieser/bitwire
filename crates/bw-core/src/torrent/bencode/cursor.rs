//! Reading one bencode token at a time, shared by both passes.

use super::{DecodeError, DecodeErrorKind};

pub(super) struct Cursor<'a> {
    pub(super) input: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn error(&self, kind: DecodeErrorKind) -> DecodeError {
        DecodeError {
            kind,
            offset: self.at,
        }
    }

    pub(super) fn peek(&self) -> Result<u8, DecodeError> {
        self.input
            .get(self.at)
            .copied()
            .ok_or_else(|| self.error(DecodeErrorKind::UnexpectedEnd))
    }

    /// Steps over a list's or dictionary's `l`, `d`, or `e`.
    pub(super) fn step(&mut self) {
        self.at += 1;
    }

    pub(super) fn integer(&mut self) -> Result<i64, DecodeError> {
        self.at += 1;
        let digits = self.until(b'e')?;
        let number = canonical_integer(digits).ok_or_else(|| self.error(DecodeErrorKind::InvalidInteger))?;
        self.at += digits.len() + 1;
        Ok(number)
    }

    pub(super) fn bytes(&mut self) -> Result<&'a [u8], DecodeError> {
        let digits = self.until(b':')?;
        let length = canonical_integer(digits)
            .and_then(|length| usize::try_from(length).ok())
            .ok_or_else(|| self.error(DecodeErrorKind::InvalidLength))?;
        let start = self.at + digits.len() + 1;
        let end = start
            .checked_add(length)
            .filter(|&end| end <= self.input.len())
            .ok_or_else(|| self.error(DecodeErrorKind::UnexpectedEnd))?;
        self.at = end;
        Ok(&self.input[start..end])
    }

    /// The bytes from here to the next `stop`, at most 20, as an `i64`
    /// has at most 19 digits and a sign.
    fn until(&self, stop: u8) -> Result<&'a [u8], DecodeError> {
        let rest = &self.input[self.at..];
        let window = &rest[..rest.len().min(21)];
        match window.iter().position(|&byte| byte == stop) {
            Some(end) => Ok(&rest[..end]),
            None if window.len() < 21 => Err(self.error(DecodeErrorKind::UnexpectedEnd)),
            None => Err(self.error(DecodeErrorKind::InvalidInteger)),
        }
    }
}

/// A decimal number with no `+`, no leading zero, and no `-0`.
fn canonical_integer(digits: &[u8]) -> Option<i64> {
    let unsigned = digits.strip_prefix(b"-").unwrap_or(digits);
    let is_digits = !unsigned.is_empty() && unsigned.iter().all(u8::is_ascii_digit);
    let has_leading_zero = unsigned.len() > 1 && unsigned[0] == b'0';
    let is_negative_zero = unsigned == b"0" && unsigned.len() < digits.len();
    if !is_digits || has_leading_zero || is_negative_zero {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}
