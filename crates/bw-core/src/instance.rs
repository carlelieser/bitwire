//! Which installation an engine is (A-105): a random 128-bit id written
//! once in the data folder, so two data folders never share a secret the
//! credential store keeps for them.

use std::fmt;

/// The id of the data folder an engine runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstanceId([u8; 16]);

impl InstanceId {
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The id as [`fmt::Display`] writes it: 32 lowercase hex digits.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.trim().as_bytes();
        if digits.len() != 32 || !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        let mut bytes = [0; 16];
        for (byte, pair) in bytes.iter_mut().zip(digits.chunks(2)) {
            let pair = std::str::from_utf8(pair).ok()?;
            *byte = u8::from_str_radix(pair, 16).ok()?;
        }
        Some(Self(bytes))
    }
}

impl fmt::Display for InstanceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_reads_back_as_written_and_nothing_else_reads_as_one() {
        let id = InstanceId::from_bytes([0xab; 16]);

        assert_eq!(InstanceId::parse(&id.to_string()), Some(id));
        assert_eq!(InstanceId::parse(&format!("{id}\n")), Some(id));
        assert_eq!(InstanceId::parse("ab"), None);
        assert_eq!(InstanceId::parse(&"zz".repeat(16)), None);
        assert_eq!(InstanceId::parse(&"+1".repeat(16)), None);
    }
}
