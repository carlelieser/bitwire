//! A speed limit as a menu label, such as "5 MB/s". The page writes it the
//! same way (`apps/ui/src/limits/rate.ts`), from the same units table.

use std::sync::LazyLock;

use serde::Deserialize;

const TABLE: &str = include_str!("../../../ui/src/limits/rateLabels.json");

/// The label of no limit.
pub const UNLIMITED: &str = "Unlimited";

#[derive(Deserialize)]
struct Unit {
    name: String,
    bytes: u64,
}

#[derive(Deserialize)]
struct Table {
    /// Largest first, ending in bytes.
    units: Vec<Unit>,
}

static UNITS: LazyLock<Vec<Unit>> = LazyLock::new(|| {
    let table: Table = serde_json::from_str(TABLE).expect("rateLabels.json lists the units");
    table.units
});

/// At most two decimals, in the largest decimal unit that holds the rate.
pub fn label(bytes_per_second: u64) -> String {
    let unit = UNITS
        .iter()
        .find(|unit| bytes_per_second >= unit.bytes)
        .or(UNITS.last())
        .expect("rateLabels.json lists the units");
    let size = u128::from(unit.bytes);
    let hundredths = (u128::from(bytes_per_second) * 100 + size / 2) / size;
    let (whole, fraction) = (hundredths / 100, hundredths % 100);
    let number = match fraction {
        0 => whole.to_string(),
        tenths if tenths % 10 == 0 => format!("{whole}.{}", tenths / 10),
        _ => format!("{whole}.{fraction:02}"),
    };
    format!("{number} {}/s", unit.name)
}
