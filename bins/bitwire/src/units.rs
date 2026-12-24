//! Sizes in IEC units, so scripts read exact values (FEATURES F-5.2
//! *Conventions*): `4.4 GiB`, `512 B`.

const UNITS: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];

/// `bytes` with one decimal, rounded half up, in the largest unit that
/// keeps the number under 1,024.
pub fn iec(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut unit = 0;
    let mut tenths = tenths_of(bytes, unit);
    while tenths >= 10_240 && unit + 1 < UNITS.len() {
        unit += 1;
        tenths = tenths_of(bytes, unit);
    }
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

/// Tenths of the unit at `index`, rounded half up.
fn tenths_of(bytes: u64, index: usize) -> u128 {
    let size = 1_u128 << (10 * (index + 1));
    (u128::from(bytes) * 10 + size / 2) / size
}

/// Bytes per second from a number with an optional unit per second: `K`,
/// `M`, `G` decimal, `Ki`, `Mi`, `Gi` binary, in either case, with an
/// optional `B` and `/s` (`5M`, `512Ki`, `1.5GB/s`); a bare number is bytes.
pub fn parse_rate(text: &str) -> Option<u64> {
    let lower = text.trim().to_ascii_lowercase();
    let body = lower.strip_suffix("/s").unwrap_or(&lower);
    let body = body.strip_suffix('b').unwrap_or(body);
    let split = body.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (number, unit) = body.split_at(split.unwrap_or(body.len()));
    let multiplier: u128 = match unit {
        "" => 1,
        "k" => 1_000,
        "m" => 1_000_000,
        "g" => 1_000_000_000,
        "ki" => 1 << 10,
        "mi" => 1 << 20,
        "gi" => 1 << 30,
        _ => return None,
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let is_number = !(whole.is_empty() && fraction.is_empty()) && fraction.len() <= 12;
    if !is_number || fraction.contains('.') {
        return None;
    }
    let digits: u128 = format!("{whole}{fraction}").parse().ok()?;
    let scaled = digits.checked_mul(multiplier)? / 10_u128.pow(fraction.len() as u32);
    u64::try_from(scaled).ok()
}
