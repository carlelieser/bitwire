//! The first pass: checks the input's form and bounds, and counts each
//! container's members, building nothing.

use super::cursor::Cursor;
use super::{DecodeError, DecodeErrorKind, DecodeLimits};

/// The member count of every list and dictionary of `input`, in the order
/// they start.
pub(super) fn members(input: &[u8], limits: DecodeLimits) -> Result<Vec<u32>, DecodeError> {
    let mut scan = Scan {
        cursor: Cursor { input, at: 0 },
        values: 0,
        limits,
        members: Vec::new(),
    };
    scan.value(0)?;
    if scan.cursor.at != input.len() {
        return Err(scan.cursor.error(DecodeErrorKind::TrailingData));
    }
    Ok(scan.members)
}

struct Scan<'a> {
    cursor: Cursor<'a>,
    values: usize,
    limits: DecodeLimits,
    members: Vec<u32>,
}

impl Scan<'_> {
    fn count(&mut self) -> Result<(), DecodeError> {
        self.values += 1;
        if self.values > self.limits.max_values {
            return Err(self.cursor.error(DecodeErrorKind::TooManyValues));
        }
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Result<(), DecodeError> {
        self.count()?;
        match self.cursor.peek()? {
            b'i' => self.cursor.integer().map(drop),
            b'0'..=b'9' => self.cursor.bytes().map(drop),
            b'l' | b'd' if depth >= self.limits.max_depth => Err(self.cursor.error(DecodeErrorKind::TooDeep)),
            b'l' => self.container(depth + 1, Self::value),
            b'd' => self.container(depth + 1, Self::entry),
            _ => Err(self.cursor.error(DecodeErrorKind::UnexpectedByte)),
        }
    }

    /// A list or a dictionary, each of whose members `member` reads.
    fn container(
        &mut self,
        depth: usize,
        member: fn(&mut Self, usize) -> Result<(), DecodeError>,
    ) -> Result<(), DecodeError> {
        let slot = self.members.len();
        self.members.push(0);
        self.cursor.step();
        let mut count: u32 = 0;
        while self.cursor.peek()? != b'e' {
            member(self, depth)?;
            count += 1;
        }
        self.cursor.step();
        self.members[slot] = count;
        Ok(())
    }

    fn entry(&mut self, depth: usize) -> Result<(), DecodeError> {
        self.count()?;
        if !self.cursor.peek()?.is_ascii_digit() {
            return Err(self.cursor.error(DecodeErrorKind::KeyNotBytes));
        }
        self.cursor.bytes()?;
        self.value(depth)
    }
}
