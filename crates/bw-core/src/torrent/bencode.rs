//! Bencode (BEP 3), the encoding of `.torrent` files and of what trackers
//! and peers send. The input is untrusted: decoding is bounded in nesting
//! and in the number of values, rejects every form that has a second
//! spelling (a leading zero, `-0`, a repeated dictionary key), and keeps
//! where each dictionary lies in the input so its bytes can be hashed as
//! they were sent.

use std::collections::HashSet;
use std::fmt;
use std::ops::Range;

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
    List(Vec<Value<'a>>),
    Dict(Dict<'a>),
}

/// A dictionary in the order it was sent, with no key twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dict<'a> {
    entries: Vec<(&'a [u8], Value<'a>)>,
    span: Range<usize>,
}

impl<'a> Dict<'a> {
    /// A dictionary built in code rather than decoded; its span is empty.
    pub fn from_entries(entries: Vec<(&'a [u8], Value<'a>)>) -> Self {
        Self { entries, span: 0..0 }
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
        self.span.clone()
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
    let mut decoder = Decoder {
        input,
        at: 0,
        values: 0,
        limits,
    };
    let value = decoder.value(0)?;
    if decoder.at != input.len() {
        return Err(decoder.error(DecodeErrorKind::TrailingData));
    }
    Ok(value)
}

struct Decoder<'a> {
    input: &'a [u8],
    at: usize,
    values: usize,
    limits: DecodeLimits,
}

impl<'a> Decoder<'a> {
    fn error(&self, kind: DecodeErrorKind) -> DecodeError {
        DecodeError {
            kind,
            offset: self.at,
        }
    }

    fn peek(&self) -> Result<u8, DecodeError> {
        self.input
            .get(self.at)
            .copied()
            .ok_or_else(|| self.error(DecodeErrorKind::UnexpectedEnd))
    }

    fn count(&mut self) -> Result<(), DecodeError> {
        self.values += 1;
        if self.values > self.limits.max_values {
            return Err(self.error(DecodeErrorKind::TooManyValues));
        }
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Result<Value<'a>, DecodeError> {
        self.count()?;
        match self.peek()? {
            b'i' => self.integer().map(Value::Integer),
            b'0'..=b'9' => self.bytes().map(Value::Bytes),
            b'l' | b'd' if depth >= self.limits.max_depth => Err(self.error(DecodeErrorKind::TooDeep)),
            b'l' => self.list(depth + 1).map(Value::List),
            b'd' => self.dict(depth + 1).map(Value::Dict),
            _ => Err(self.error(DecodeErrorKind::UnexpectedByte)),
        }
    }

    fn integer(&mut self) -> Result<i64, DecodeError> {
        self.at += 1;
        let digits = self.until(b'e')?;
        let number = canonical_integer(digits).ok_or_else(|| self.error(DecodeErrorKind::InvalidInteger))?;
        self.at += digits.len() + 1;
        Ok(number)
    }

    fn bytes(&mut self) -> Result<&'a [u8], DecodeError> {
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

    fn list(&mut self, depth: usize) -> Result<Vec<Value<'a>>, DecodeError> {
        self.at += 1;
        let mut items = Vec::new();
        while self.peek()? != b'e' {
            items.push(self.value(depth)?);
        }
        self.at += 1;
        Ok(items)
    }

    fn dict(&mut self, depth: usize) -> Result<Dict<'a>, DecodeError> {
        let start = self.at;
        self.at += 1;
        let mut entries: Vec<(&'a [u8], Value<'a>)> = Vec::new();
        let mut keys = KeySet::default();
        while self.peek()? != b'e' {
            let key = self.key()?;
            if !keys.insert(key, &entries) {
                return Err(self.error(DecodeErrorKind::DuplicateKey));
            }
            let value = self.value(depth)?;
            entries.push((key, value));
        }
        self.at += 1;
        Ok(Dict {
            entries,
            span: start..self.at,
        })
    }

    fn key(&mut self) -> Result<&'a [u8], DecodeError> {
        self.count()?;
        if !self.peek()?.is_ascii_digit() {
            return Err(self.error(DecodeErrorKind::KeyNotBytes));
        }
        self.bytes()
    }
}

/// The keys of one dictionary. Keys sent in order, as BEP 3 asks, cannot
/// repeat, so only a dictionary that breaks the order pays for a set.
#[derive(Default)]
struct KeySet<'a> {
    unsorted: Option<HashSet<&'a [u8]>>,
}

impl<'a> KeySet<'a> {
    /// Whether `key` is new to the dictionary whose entries so far are `entries`.
    fn insert(&mut self, key: &'a [u8], entries: &[(&'a [u8], Value<'a>)]) -> bool {
        if let Some(set) = &mut self.unsorted {
            return set.insert(key);
        }
        match entries.last() {
            Some((last, _)) if key <= *last => {
                let mut set: HashSet<&'a [u8]> = entries.iter().map(|(name, _)| *name).collect();
                let is_new = set.insert(key);
                self.unsorted = Some(set);
                is_new
            }
            _ => true,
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

/// The bencode of `value`, dictionary entries in their given order.
pub fn encode(value: &Value<'_>) -> Vec<u8> {
    let mut output = Vec::new();
    write_value(value, &mut output);
    output
}

fn write_value(value: &Value<'_>, output: &mut Vec<u8>) {
    match value {
        Value::Integer(number) => output.extend_from_slice(format!("i{number}e").as_bytes()),
        Value::Bytes(bytes) => write_bytes(bytes, output),
        Value::List(items) => {
            output.push(b'l');
            items.iter().for_each(|item| write_value(item, output));
            output.push(b'e');
        }
        Value::Dict(dict) => {
            output.push(b'd');
            for (key, item) in dict.entries() {
                write_bytes(key, output);
                write_value(item, output);
            }
            output.push(b'e');
        }
    }
}

fn write_bytes(bytes: &[u8], output: &mut Vec<u8>) {
    output.extend_from_slice(bytes.len().to_string().as_bytes());
    output.push(b':');
    output.extend_from_slice(bytes);
}
