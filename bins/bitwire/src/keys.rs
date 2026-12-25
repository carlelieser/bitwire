//! The add key of each row `add` sends (ARCHITECTURE §9.2, A-147): 128
//! random bits from the system, so a reply lost to a dropped connection
//! is sent again and adds nothing twice.

use crate::exit;
use crate::failure::Failure;

/// The bytes of one key.
const KEY_BYTES: usize = 16;

/// Where a key's random bits come from.
pub trait KeySource {
    /// Fills `bytes` with random bits, or says why it can't.
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), String>;
}

/// The system's random source.
pub struct SystemKeys;

impl KeySource for SystemKeys {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), String> {
        getrandom::fill(bytes).map_err(|error| error.to_string())
    }
}

/// `count` keys, as 32 hex digits each. A source that fails ends the
/// command before anything is sent: no weaker key stands in.
pub fn keys(source: &mut dyn KeySource, count: usize) -> Result<Vec<String>, Failure> {
    (0..count).map(|_| key(source)).collect()
}

fn key(source: &mut dyn KeySource) -> Result<String, Failure> {
    let mut bytes = [0; KEY_BYTES];
    source.fill(&mut bytes).map_err(|reason| {
        Failure::new(
            exit::FAILURE,
            format!("Bitwire can't make the add's keys: {reason}"),
        )
    })?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
