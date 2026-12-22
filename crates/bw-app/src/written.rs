//! The bytes a running attempt has on disk, to the byte. A block counts as
//! complete only once every byte of it is written, whichever connections
//! wrote them, so ranges need not start or end on block boundaries.

use std::ops::Range;

/// Ranges written since the attempt began: sorted, not touching.
#[derive(Debug, Default)]
pub(crate) struct Written(Vec<Range<u64>>);

impl Written {
    /// Adds `range` and returns the written run that now holds it.
    pub fn add(&mut self, range: Range<u64>) -> Range<u64> {
        let first = self.0.partition_point(|written| written.end < range.start);
        let last = self.0.partition_point(|written| written.start <= range.end);
        let merged = self.0[first..last].iter().fold(range, |run, written| {
            run.start.min(written.start)..run.end.max(written.end)
        });
        self.0.splice(first..last, std::iter::once(merged.clone()));
        merged
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_that_touch_or_overlap_join_one_run() {
        let mut written = Written::default();
        assert_eq!(written.add(10..20), 10..20);
        assert_eq!(written.add(30..40), 30..40, "apart from the first");
        assert_eq!(written.add(20..30), 10..40, "fills the gap");
        assert_eq!(written.add(0..5), 0..5);
        assert_eq!(written.add(4..12), 0..40, "overlaps both sides");
    }
}
