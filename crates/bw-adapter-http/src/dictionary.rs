//! Structured-field dictionaries (RFC 8941 §4.2.2), as `Repr-Digest` and
//! `Content-Digest` send them. A field that does not parse is ignored
//! whole; of duplicate keys the last value counts, in the first's place.
//! Only byte sequences carry a value here: any other item, an inner list,
//! and every parameter are checked for syntax and then dropped.

use base64::Engine;
use base64::alphabet::STANDARD as ALPHABET;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};

/// Byte sequences as RFC 8941 §4.2.7 asks parsers to read them: padding
/// and non-zero pad bits are allowed, not required.
pub(crate) const BYTE_SEQUENCE: GeneralPurpose = GeneralPurpose::new(
    &ALPHABET,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// One member: its key, and the bytes of its value when that is a byte
/// sequence.
pub(crate) type Member = (String, Option<Vec<u8>>);

/// The members of `value`, in order; `None` when it is not a dictionary.
pub(crate) fn parse(value: &str) -> Option<Vec<Member>> {
    let mut input = Input(value.trim_matches(' ').as_bytes());
    let mut members: Vec<Member> = Vec::new();
    while !input.is_empty() {
        let (key, bytes) = member(&mut input)?;
        match members.iter_mut().find(|(earlier, _)| *earlier == key) {
            Some(earlier) => earlier.1 = bytes,
            None => members.push((key, bytes)),
        }
        input.skip_ows();
        if input.is_empty() {
            break;
        }
        input.expect(b',')?;
        input.skip_ows();
        if input.is_empty() {
            return None;
        }
    }
    Some(members)
}

fn member(input: &mut Input<'_>) -> Option<Member> {
    let key = input.key()?;
    if !input.eat(b'=') {
        parameters(input)?;
        return Some((key, None));
    }
    let bytes = if input.peek() == Some(b'(') {
        inner_list(input)?;
        None
    } else {
        bare_item(input)?
    };
    parameters(input)?;
    Some((key, bytes))
}

fn inner_list(input: &mut Input<'_>) -> Option<()> {
    input.expect(b'(')?;
    loop {
        input.skip_sp();
        if input.eat(b')') {
            return Some(());
        }
        bare_item(input)?;
        parameters(input)?;
        let is_end = input.peek() == Some(b')');
        if !is_end && input.peek() != Some(b' ') {
            return None;
        }
    }
}

fn parameters(input: &mut Input<'_>) -> Option<()> {
    while input.eat(b';') {
        input.skip_sp();
        input.key()?;
        if input.eat(b'=') {
            bare_item(input)?;
        }
    }
    Some(())
}

/// A bare item; `Some(bytes)` for a byte sequence, `None` for the others.
fn bare_item(input: &mut Input<'_>) -> Option<Option<Vec<u8>>> {
    match input.peek()? {
        b':' => byte_sequence(input).map(Some),
        b'"' => string(input).map(|()| None),
        b'?' => boolean(input).map(|()| None),
        b'-' | b'0'..=b'9' => number(input).map(|()| None),
        b'*' | b'a'..=b'z' | b'A'..=b'Z' => {
            input.take_while(|byte| is_tchar(byte) || byte == b':' || byte == b'/');
            Some(None)
        }
        _ => None,
    }
}

fn byte_sequence(input: &mut Input<'_>) -> Option<Vec<u8>> {
    input.expect(b':')?;
    let encoded = input.take_while(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte));
    input.expect(b':')?;
    BYTE_SEQUENCE.decode(encoded).ok()
}

fn string(input: &mut Input<'_>) -> Option<()> {
    input.expect(b'"')?;
    loop {
        match input.next()? {
            b'"' => return Some(()),
            b'\\' => matches!(input.next()?, b'"' | b'\\').then_some(())?,
            byte if (0x20..0x7f).contains(&byte) => {}
            _ => return None,
        }
    }
}

fn boolean(input: &mut Input<'_>) -> Option<()> {
    input.expect(b'?')?;
    matches!(input.next()?, b'0' | b'1').then_some(())
}

/// An integer of up to 15 digits, or a decimal of up to 12 and 3.
fn number(input: &mut Input<'_>) -> Option<()> {
    input.eat(b'-');
    let whole = input.take_while(|byte| byte.is_ascii_digit()).len();
    if !input.eat(b'.') {
        return (1..=15).contains(&whole).then_some(());
    }
    let fraction = input.take_while(|byte| byte.is_ascii_digit()).len();
    ((1..=12).contains(&whole) && (1..=3).contains(&fraction)).then_some(())
}

fn is_tchar(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    fn next(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn eat(&mut self, byte: u8) -> bool {
        let is_next = self.peek() == Some(byte);
        if is_next {
            self.0 = &self.0[1..];
        }
        is_next
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        self.eat(byte).then_some(())
    }

    fn take_while(&mut self, keep: impl Fn(u8) -> bool) -> &'a str {
        let length = self.0.iter().take_while(|byte| keep(**byte)).count();
        let (taken, rest) = self.0.split_at(length);
        self.0 = rest;
        std::str::from_utf8(taken).unwrap_or_default()
    }

    fn skip_sp(&mut self) {
        self.take_while(|byte| byte == b' ');
    }

    fn skip_ows(&mut self) {
        self.take_while(|byte| byte == b' ' || byte == b'\t');
    }

    /// A key: a lower-case letter or `*`, then lower-case letters,
    /// digits, `_`, `-`, `.`, and `*`.
    fn key(&mut self) -> Option<String> {
        let first = self.peek()?;
        if !(first.is_ascii_lowercase() || first == b'*') {
            return None;
        }
        let key = self
            .take_while(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-.*".contains(&byte));
        Some(key.to_owned())
    }
}
