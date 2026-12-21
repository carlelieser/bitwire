//! The ids notifications are shown under: random, so another program cannot
//! name one of Bitwire's notifications it has not seen.

const PREFIX: &str = "bitwire-";
const RANDOM_BYTES: usize = 16;

/// `bitwire-` and 32 lowercase hexadecimal digits.
pub fn fresh() -> Result<String, String> {
    let mut random = [0u8; RANDOM_BYTES];
    getrandom::fill(&mut random)
        .map_err(|error| format!("Bitwire can't make an id for a notification: {error}."))?;
    let digits: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{PREFIX}{digits}"))
}

/// Whether `id` has the form [`fresh`] gives.
pub fn is_valid(id: &str) -> bool {
    id.strip_prefix(PREFIX).is_some_and(|digits| {
        let is_hex = digits
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        digits.len() == RANDOM_BYTES * 2 && is_hex
    })
}
