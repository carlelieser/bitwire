//! Input is untrusted: decoding is bounded, refuses every form with a second spelling, and keeps
//! each dictionary's span so its bytes hash as sent. Two passes, so each container is built at its
//! exact size.

use std::fmt;
use std::ops::Range;

mod build;
mod cursor;
mod encode;
mod scan;

pub use encode::encode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeLimits {
    pub max_depth: usize,
    pub max_values: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Integer(i64),
    Bytes(&'a [u8]),
    List(Box<[Value<'a>]>),
    Dict(Dict<'a>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dict<'a> {
    entries: Box<[(&'a [u8], Value<'a>)]>,
    span: Range<u32>,
}

impl<'a> Dict<'a> {
    pub fn get(&self, key: &str) -> Option<&Value<'a>> {
        self.entries
            .iter()
            .find(|(name, _)| *name == key.as_bytes())
            .map(|(_, value)| value)
    }

    pub fn entries(&self) -> &[(&'a [u8], Value<'a>)] {
        &self.entries
    }

    pub fn span(&self) -> Range<usize> {
        self.span.start as usize..self.span.end as usize
    }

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeError {
    pub kind: DecodeErrorKind,
    pub offset: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeErrorKind {
    UnexpectedEnd,
    UnexpectedByte,
    InvalidInteger,
    InvalidLength,
    KeyNotBytes,
    DuplicateKey,
    TooDeep,
    TooManyValues,
    TrailingData,
    /// Past where a `u32` span can point.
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
