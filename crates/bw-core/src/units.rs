//! Sizes and durations as settings write them: `"1MiB"`, `"512KiB"`,
//! `"250ms"`, `"5m"` (ARCHITECTURE §12.4).

use std::time::Duration;

const SIZE_UNITS: [(&str, u64); 7] = [
    ("GiB", 1 << 30),
    ("MiB", 1 << 20),
    ("KiB", 1 << 10),
    ("GB", 1_000_000_000),
    ("MB", 1_000_000),
    ("KB", 1_000),
    ("B", 1),
];

const DURATION_UNITS: [(&str, u64); 4] = [("h", 3_600_000), ("m", 60_000), ("s", 1_000), ("ms", 1)];

/// Bytes from a number with an optional unit; a bare number is bytes.
pub fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, unit) = split_number(text);
    let multiplier = if unit.is_empty() {
        1
    } else {
        SIZE_UNITS.iter().find(|(name, _)| *name == unit)?.1
    };
    number.parse::<u64>().ok()?.checked_mul(multiplier)
}

/// The largest binary unit that holds `bytes` exactly.
pub fn format_size(bytes: u64) -> String {
    let binary = SIZE_UNITS
        .iter()
        .filter(|(name, _)| name.ends_with("iB") || *name == "B");
    format_exact(bytes, binary)
}

/// A rate in bytes per second, written like a size in the largest unit,
/// binary or decimal, that holds it exactly: `5MB`, `512KiB`.
pub fn format_rate(bytes_per_second: u64) -> String {
    format_exact(bytes_per_second, SIZE_UNITS.iter())
}

/// A duration from a number and a unit: `ms`, `s`, `m`, or `h`.
pub fn parse_duration(text: &str) -> Option<Duration> {
    let (number, unit) = split_number(text.trim());
    let multiplier = DURATION_UNITS.iter().find(|(name, _)| *name == unit)?.1;
    let millis = number.parse::<u64>().ok()?.checked_mul(multiplier)?;
    Some(Duration::from_millis(millis))
}

/// The largest unit that holds `duration` exactly, to the millisecond.
pub fn format_duration(duration: Duration) -> String {
    let millis = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
    format_exact(millis, DURATION_UNITS.iter())
}

fn split_number(text: &str) -> (&str, &str) {
    let digits = text
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(text.len());
    (&text[..digits], text[digits..].trim_start())
}

fn format_exact<'unit>(value: u64, units: impl Iterator<Item = &'unit (&'static str, u64)>) -> String {
    let mut units = units.peekable();
    while let Some((name, size)) = units.next() {
        let is_last = units.peek().is_none();
        if value.is_multiple_of(*size) && (value >= *size || is_last) {
            return format!("{}{name}", value / size);
        }
    }
    unreachable!("the last unit is 1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_round_trip_through_their_largest_exact_unit() {
        assert_eq!(parse_size("1MiB"), Some(1 << 20));
        assert_eq!(parse_size(" 256 KiB "), Some(256 << 10));
        assert_eq!(parse_size("5MB"), Some(5_000_000));
        assert_eq!(parse_size("4096"), Some(4096));
        assert_eq!(format_size(1 << 20), "1MiB");
        assert_eq!(format_size(1536 << 10), "1536KiB");
        assert_eq!(format_size(1000), "1000B");
        assert_eq!(format_size(0), "0B");
    }

    #[test]
    fn rates_read_back_in_the_unit_they_were_written_in() {
        assert_eq!(format_rate(5_000_000), "5MB");
        assert_eq!(format_rate(500_000), "500KB");
        assert_eq!(format_rate(1 << 20), "1MiB");
        assert_eq!(format_rate(1_234), "1234B");
    }

    #[test]
    fn sizes_without_a_known_unit_or_number_are_refused() {
        for text in ["", "MiB", "1 TB", "1.5MiB", "-1MiB", "99999999999GiB"] {
            assert_eq!(parse_size(text), None, "{text:?}");
        }
    }

    #[test]
    fn durations_round_trip_through_their_largest_exact_unit() {
        assert_eq!(parse_duration("250ms"), Some(Duration::from_millis(250)));
        assert_eq!(parse_duration("5m"), Some(Duration::from_secs(300)));
        assert_eq!(format_duration(Duration::from_secs(300)), "5m");
        assert_eq!(format_duration(Duration::from_secs(90)), "90s");
        assert_eq!(format_duration(Duration::from_millis(1500)), "1500ms");
        assert_eq!(format_duration(Duration::ZERO), "0ms");
        assert_eq!(parse_duration("5"), None);
        assert_eq!(parse_duration("1d"), None);
    }
}
