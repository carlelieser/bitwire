//! Bencode (BEP 3), the encoding of `.torrent` files and of what trackers
//! and peers send. The input is untrusted: decoding is bounded in nesting
//! and in the number of values, rejects every form that has a second
//! spelling (a leading zero, `-0`, a repeated dictionary key), and keeps
//! where each dictionary lies in the input so its bytes can be hashed as
//! they were sent.
//!
//! A decode reads the input twice. The first pass checks it and counts
//! each list's and dictionary's members, taking nothing but four bytes per
//! container for the count; the second builds each container at exactly
//! its size. A value is 32 bytes and a dictionary entry 48 (its key is a
//! value too), and every value takes at least two input bytes, so what a
//! decode holds is at most 36 bytes per value counted: at most 18 bytes
//! per input byte, and never more than `max_values` times 36. A dictionary
//! sent out of key order also holds a list of its keys, 16 bytes each,
//! while it is checked for a repeated key.

use std::fmt;
use std::ops::Range;

mod build;
mod cursor;
mod encode;
mod scan;

pub use encode::encode;

/// The most a decode may build; past either, the input is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeLimits {
    /// Lists and dictionaries inside one another.
    pub max_depth: usize,
    /// Values of any kind, dictionary keys included.
    pub max_values: usize,
}

/// A decoded value; strings borrow from the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Integer(i64),
    Bytes(&'a [u8]),
    List(Box<[Value<'a>]>),
    Dict(Dict<'a>),
}

/// A dictionary in the order it was sent, with no key twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dict<'a> {
    entries: Box<[(&'a [u8], Value<'a>)]>,
    span: Range<u32>,
}

impl<'a> Dict<'a> {
    /// A dictionary built in code rather than decoded; its span is empty.
    pub fn from_entries(entries: Vec<(&'a [u8], Value<'a>)>) -> Self {
        Self {
            entries: entries.into_boxed_slice(),
            span: 0..0,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value<'a>> {
        self.entries
            .iter()
            .find(|(name, _)| *name == key.as_bytes())
            .map(|(_, value)| value)
    }

    pub fn entries(&self) -> &[(&'a [u8], Value<'a>)] {
        &self.entries
    }

    /// Where the dictionary lies in the input, from its `d` to its `e`.
    pub fn span(&self) -> Range<usize> {
        self.span.start as usize..self.span.end as usize
    }

    /// Whether the keys came in the order BEP 3 asks: by their bytes, each
    /// after the one before.
    pub fn is_sorted(&self) -> bool {
        self.entries.windows(2).all(|pair| pair[0].0 < pair[1].0)
    }

    pub fn integer(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Value::Integer(number) => Some(*number),
            _ => None,
        }
    }

    pub fn bytes(&self, key: &str) -> Option<&'a [u8]> {
        match self.get(key)? {
            Value::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn dict(&self, key: &str) -> Option<&Dict<'a>> {
        match self.get(key)? {
            Value::Dict(dict) => Some(dict),
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> Option<&[Value<'a>]> {
        match self.get(key)? {
            Value::List(items) => Some(items),
            _ => None,
        }
    }
}

/// Why an input is not bencode, and where decoding stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeError {
    pub kind: DecodeErrorKind,
    pub offset: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeErrorKind {
    UnexpectedEnd,
    UnexpectedByte,
    /// Empty, a leading zero, `-0`, or out of range.
    InvalidInteger,
    InvalidLength,
    KeyNotBytes,
    DuplicateKey,
    TooDeep,
    TooManyValues,
    /// Bytes after the one top-level value.
    TrailingData,
    /// An input of 4 GiB or more, past where a span can point.
    InputTooLong,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid bencode at byte {}: {:?}",
            self.offset, self.kind
        )
    }
}

impl std::error::Error for DecodeError {}

/// Decodes exactly one value that spans all of `input`.
pub fn decode(input: &[u8], limits: DecodeLimits) -> Result<Value<'_>, DecodeError> {
    if u32::try_from(input.len()).is_err() {
        return Err(DecodeError {
            kind: DecodeErrorKind::InputTooLong,
            offset: 0,
        });
    }
    let members = scan::members(input, limits)?;
    build::value(input, &members)
}
