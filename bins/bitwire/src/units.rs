//! Sizes in IEC units, so scripts read exact values.

use std::num::IntErrorKind;

const UNITS: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];

/// `bytes` with one decimal, rounded half up, in the largest unit that
/// keeps the number under 1,024.
pub fn iec(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let unit = largest_unit(bytes);
    let tenths = tenths_of(bytes, unit);
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

/// Two sizes in the unit their total takes, as `1.9/4.4 GiB`.
pub fn pair(done: u64, total: u64) -> String {
    if total < 1024 {
        return format!("{done} {total} B");
    }
    let unit = largest_unit(total);
    let done = tenths_of(done, unit);
    let total = tenths_of(total, unit);
    format!(
        "{}.{}/{}.{} {}",
        done / 10,
        done % 10,
        total / 10,
        total % 10,
        UNITS[unit]
    )
}

/// The largest unit that keeps `bytes` under 1,024 of it.
fn largest_unit(bytes: u64) -> usize {
    let mut unit = 0;
    let mut tenths = tenths_of(bytes, unit);
    while tenths >= 10_240 && unit + 1 < UNITS.len() {
        unit += 1;
        tenths = tenths_of(bytes, unit);
    }
    unit
}

fn tenths_of(bytes: u64, index: usize) -> u128 {
    let size = 1_u128 << (10 * (index + 1));
    (u128::from(bytes) * 10 + size / 2) / size
}

/// A download limit as its speed reads: `unlimited`, or an IEC rate.
pub fn speed(limit: Option<u64>) -> String {
    limit.map_or_else(|| "unlimited".to_owned(), |bytes| format!("{}/s", iec(bytes)))
}

/// Seconds as `3m 12s`, the time a download took or the engine has been up.
pub fn elapsed(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    if seconds < 3600 {
        return format!("{}m {}s", seconds / 60, seconds % 60);
    }
    format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unread {
    NotASpeed,
    /// A lower-case `b` reads as bits: `fix` is the speed in bytes, as `5M or 5MB`.
    Bits {
        fix: String,
    },
    TooLarge,
    BelowOneByte,
}

struct Speed<'a> {
    number: &'a str,
    prefix: &'a str,
    mark: Option<char>,
}

/// A bare number is MB/s, as in the palette, and `b` is refused as bits.
pub fn parse_rate(text: &str) -> Result<u64, Unread> {
    let speed = split(text.trim());
    let multiplier = multiplier(&speed.prefix.to_ascii_lowercase(), speed.mark.is_some())?;
    let (whole, fraction) = speed.number.split_once('.').unwrap_or((speed.number, ""));
    if (whole.is_empty() && fraction.is_empty()) || fraction.contains('.') {
        return Err(Unread::NotASpeed);
    }
    if speed.mark == Some('b') {
        return Err(Unread::Bits {
            fix: in_bytes(&speed),
        });
    }
    let fraction = fraction.trim_end_matches('0');
    if fraction.len() > MAX_FRACTION {
        return finer(whole, fraction, multiplier);
    }
    let scaled = scaled(whole, fraction, multiplier)?;
    let is_zero = fraction.is_empty() && whole.trim_start_matches('0').is_empty();
    if scaled == 0 && !is_zero {
        return Err(Unread::BelowOneByte);
    }
    u64::try_from(scaled).map_err(|_| Unread::TooLarge)
}

/// The most digits after the point a speed is read to.
const MAX_FRACTION: usize = 12;

/// A speed written to more digits than it is read to: below 1 B/s when
/// its first digits say so, otherwise not a speed.
fn finer(whole: &str, fraction: &str, multiplier: u128) -> Result<u64, Unread> {
    match scaled(whole, &fraction[..MAX_FRACTION], multiplier)? {
        0 => Err(Unread::BelowOneByte),
        _ => Err(Unread::NotASpeed),
    }
}

fn scaled(whole: &str, fraction: &str, multiplier: u128) -> Result<u128, Unread> {
    let digits: u128 = format!("{whole}{fraction}")
        .parse()
        .map_err(|error: std::num::ParseIntError| match error.kind() {
            IntErrorKind::PosOverflow => Unread::TooLarge,
            _ => Unread::NotASpeed,
        })?;
    Ok(digits.checked_mul(multiplier).ok_or(Unread::TooLarge)? / 10_u128.pow(fraction.len() as u32))
}

fn split(text: &str) -> Speed<'_> {
    let body = text
        .strip_suffix("/s")
        .or_else(|| text.strip_suffix("/S"))
        .unwrap_or(text);
    let (body, mark) = match body.chars().last() {
        Some(mark @ ('B' | 'b')) => (&body[..body.len() - 1], Some(mark)),
        _ => (body, None),
    };
    let at = body.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (number, prefix) = body.split_at(at.unwrap_or(body.len()));
    Speed { number, prefix, mark }
}

/// Bytes in one of `prefix`; with none, a byte when marked, else a MB.
fn multiplier(prefix: &str, is_marked: bool) -> Result<u128, Unread> {
    Ok(match prefix {
        "" if is_marked => 1,
        "" => 1_000_000,
        "k" => 1_000,
        "m" => 1_000_000,
        "g" => 1_000_000_000,
        "ki" => 1 << 10,
        "mi" => 1 << 20,
        "gi" => 1 << 30,
        _ => return Err(Unread::NotASpeed),
    })
}

fn in_bytes(speed: &Speed<'_>) -> String {
    let mut prefix = speed.prefix.to_ascii_lowercase();
    if let Some(first) = prefix.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let number = speed.number;
    if prefix.is_empty() {
        return format!("{number}B");
    }
    format!("{number}{prefix} or {number}{prefix}B")
}

#[cfg(test)]
mod tests {
    use super::elapsed;

    #[test]
    fn seconds_read_as_minutes_and_seconds() {
        assert_eq!(elapsed(12), "12s");
        assert_eq!(elapsed(192), "3m 12s");
        assert_eq!(elapsed(3720), "1h 2m");
    }
}
