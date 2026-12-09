//! How ranges are divided between connections (ARCHITECTURE §7.2).

use std::ops::Range;

use super::BLOCK_SIZE;

/// A range split in two: what the donor keeps, then what it gives away.
pub type Halves = (Range<u64>, Range<u64>);

/// Splits `range` at its midpoint, rounded down to a block boundary. The
/// donor keeps the first part; the second goes to an idle connection.
/// `None` when either part would be shorter than `min_segment`.
pub fn split(range: &Range<u64>, min_segment: u64) -> Option<Halves> {
    let midpoint = range.start + (range.end.saturating_sub(range.start)) / 2;
    let at = midpoint - midpoint % BLOCK_SIZE;
    let minimum = min_segment.max(1);
    let is_wide_enough = at > range.start && at - range.start >= minimum && range.end - at >= minimum;
    is_wide_enough.then_some((range.start..at, at..range.end))
}

/// The ranges to open first: the `missing` ranges, split largest first
/// until there are `connections` of them or none splits further.
pub fn initial(missing: &[Range<u64>], connections: usize, min_segment: u64) -> Vec<Range<u64>> {
    let mut ranges: Vec<Range<u64>> = missing
        .iter()
        .filter(|range| range.start < range.end)
        .cloned()
        .collect();
    while ranges.len() < connections {
        let Some((index, halves)) = largest_split(&ranges, min_segment) else {
            break;
        };
        ranges[index] = halves.0;
        ranges.insert(index + 1, halves.1);
    }
    ranges
}

fn largest_split(ranges: &[Range<u64>], min_segment: u64) -> Option<(usize, Halves)> {
    let (index, largest) = ranges
        .iter()
        .enumerate()
        .max_by_key(|(_, range)| range.end - range.start)?;
    split(largest, min_segment).map(|halves| (index, halves))
}
