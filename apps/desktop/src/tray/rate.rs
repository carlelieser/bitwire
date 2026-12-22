//! A speed limit as a menu label, such as "5 MB/s". The page writes it the
//! same way (`apps/ui/src/limits/rate.ts`); `rateLabels.json` holds the units
//! and examples that both sides' tests check.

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

/// One decimal, in the largest decimal unit that holds the rate. A rate that
/// rounds up to 1000 of a unit is one of the next unit.
pub fn label(bytes_per_second: u64) -> String {
    let index = UNITS
        .iter()
        .position(|unit| bytes_per_second >= unit.bytes)
        .unwrap_or(UNITS.len() - 1);
    let size = u128::from(UNITS[index].bytes);
    let tenths = (u128::from(bytes_per_second) * 10 + size / 2) / size;
    let carries = tenths == 10_000 && index > 0;
    let (number, unit) = match (carries, index.checked_sub(1)) {
        (true, Some(larger)) => ("1".to_string(), &UNITS[larger]),
        _ => (decimal(tenths), &UNITS[index]),
    };
    format!("{number} {}/s", unit.name)
}

fn decimal(tenths: u128) -> String {
    match (tenths / 10, tenths % 10) {
        (whole, 0) => whole.to_string(),
        (whole, fraction) => format!("{whole}.{fraction}"),
    }
}
