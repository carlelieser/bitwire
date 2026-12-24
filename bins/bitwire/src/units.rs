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
