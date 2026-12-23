//! A resource's ranges as `job.get` shows them: at most
//! [`MAX_SHOWN_RANGES`] a list, so a file broken into millions of pieces
//! still has a view that fits a message (ARCHITECTURE §9.2).

use std::ops::Range;

use super::BLOCK_SIZE;

/// The most ranges a list of a segments view holds.
pub const MAX_SHOWN_RANGES: usize = 4_096;

/// Ranges as a view shows them, and the cell they were read at when the
/// exact ones were too many.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub complete: Vec<Range<u64>>,
    pub failed: Vec<Range<u64>>,
    /// `None` when the ranges are exact.
    pub cell_bytes: Option<u64>,
}

/// The resource's size, and the most ranges a list may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownBound {
    pub size: Option<u64>,
    pub max_ranges: usize,
}

impl ShownBound {
    /// The bound a view has, for a resource of `size`.
    pub fn of(size: Option<u64>) -> Self {
        Self {
            size,
            max_ranges: MAX_SHOWN_RANGES,
        }
    }
}

/// `complete` and `failed` as they are, when each has at most the bound's
/// ranges; else both read at the smallest cell, a power of two of blocks,
/// that cuts the resource into no more cells than that: a cell is complete
/// only when every byte of it is, and failed when any byte is, so the view
/// never shows more done than is.
pub fn shown(complete: &[Range<u64>], failed: &[Range<u64>], bound: ShownBound) -> Shown {
    let max = bound.max_ranges;
    if complete.len() <= max && failed.len() <= max {
        return Shown {
            complete: complete.to_vec(),
            failed: failed.to_vec(),
            cell_bytes: None,
        };
    }
    let last = |ranges: &[Range<u64>]| ranges.last().map_or(0, |range| range.end);
    let extent = bound.size.unwrap_or_else(|| last(complete).max(last(failed)));
    let cell = cell_for(extent, max);
    Shown {
        complete: merged(complete.iter().filter_map(|range| inward(range, cell, extent))),
        failed: merged(failed.iter().map(|range| outward(range, cell, extent))),
        cell_bytes: Some(cell),
    }
}

/// The smallest power of two of blocks that cuts `extent` into at most
/// `max` cells.
fn cell_for(extent: u64, max: usize) -> u64 {
    let cells = u64::try_from(max.max(1)).unwrap_or(u64::MAX);
    let mut cell = BLOCK_SIZE;
    while extent.div_ceil(cell) > cells {
        cell = cell.saturating_mul(2);
    }
    cell
}

/// The whole cells inside `range`; the resource's last cell counts whole
/// when the range reaches the end.
fn inward(range: &Range<u64>, cell: u64, extent: u64) -> Option<Range<u64>> {
    let start = range.start.div_ceil(cell).saturating_mul(cell);
    let end = if range.end >= extent {
        range.end
    } else {
        range.end / cell * cell
    };
    (start < end).then_some(start..end)
}

/// The cells `range` touches.
fn outward(range: &Range<u64>, cell: u64, extent: u64) -> Range<u64> {
    let end = range.end.div_ceil(cell).saturating_mul(cell);
    range.start / cell * cell..end.min(extent.max(range.end))
}

/// Ranges in order, those that touch or overlap made one.
fn merged(ranges: impl Iterator<Item = Range<u64>>) -> Vec<Range<u64>> {
    let mut out: Vec<Range<u64>> = Vec::new();
    for range in ranges {
        match out.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => out.push(range),
        }
    }
    out
}
