//! The second pass: builds each container at the size the first counted,
//! over input the first has checked.

use std::slice;

use super::cursor::Cursor;
use super::{DecodeError, DecodeErrorKind, Dict, Value};

pub(super) fn value<'a>(input: &'a [u8], members: &[u32]) -> Result<Value<'a>, DecodeError> {
    let mut build = Build {
        cursor: Cursor { input, at: 0 },
        members: members.iter(),
    };
    build.value()
}

struct Build<'a, 'm> {
    cursor: Cursor<'a>,
    members: slice::Iter<'m, u32>,
}

impl<'a> Build<'a, '_> {
    fn value(&mut self) -> Result<Value<'a>, DecodeError> {
        match self.cursor.peek()? {
            b'i' => self.cursor.integer().map(Value::Integer),
            b'l' => self.list().map(Value::List),
            b'd' => self.dict().map(Value::Dict),
            _ => self.cursor.bytes().map(Value::Bytes),
        }
    }

    fn count(&mut self) -> usize {
        self.members.next().map_or(0, |&count| count as usize)
    }

    fn list(&mut self) -> Result<Box<[Value<'a>]>, DecodeError> {
        let count = self.count();
        let mut items = Vec::with_capacity(count);
        self.cursor.step();
        for _ in 0..count {
            items.push(self.value()?);
        }
        self.cursor.step();
        Ok(items.into_boxed_slice())
    }

    fn dict(&mut self) -> Result<Dict<'a>, DecodeError> {
        let start = self.cursor.at;
        let count = self.count();
        let mut entries = Vec::with_capacity(count);
        self.cursor.step();
        for _ in 0..count {
            let key = self.cursor.bytes()?;
            entries.push((key, self.value()?));
        }
        self.cursor.step();
        let dict = Dict {
            entries: entries.into_boxed_slice(),
            span: span(start, self.cursor.at),
        };
        if !dict.is_sorted() && has_repeated_key(&dict) {
            return Err(DecodeError {
                kind: DecodeErrorKind::DuplicateKey,
                offset: start,
            });
        }
        Ok(dict)
    }
}

/// Offsets within an input the decode has bounded to fit a `u32`.
fn span(start: usize, end: usize) -> std::ops::Range<u32> {
    let offset = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
    offset(start)..offset(end)
}

/// Whether a dictionary sent out of key order names a key twice.
fn has_repeated_key(dict: &Dict<'_>) -> bool {
    let mut keys: Vec<&[u8]> = dict.entries.iter().map(|(key, _)| *key).collect();
    keys.sort_unstable();
    keys.windows(2).any(|pair| pair[0] == pair[1])
}
