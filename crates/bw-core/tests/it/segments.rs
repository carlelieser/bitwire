// One-element lists of byte ranges are the point of these tests, not a typo for a range.
#![allow(clippy::single_range_in_vec_init)]

use std::ops::Range;

use bw_core::segment::{BLOCK_SIZE, Counts, SegmentMap, SegmentMapError, initial, split};
use proptest::prelude::*;

const MIB: u64 = 1024 * 1024;

fn ranges_within(size: u64) -> impl Strategy<Value = Vec<Range<u64>>> {
    prop::collection::vec((0..=size, 0..=size), 0..12)
        .prop_map(|pairs| pairs.into_iter().map(|(a, b)| a.min(b)..a.max(b)).collect())
}

fn is_boundary(offset: u64, size: u64) -> bool {
    offset.is_multiple_of(BLOCK_SIZE) || offset == size
}

proptest! {
    #[test]
    fn missing_and_completed_bytes_partition_the_resource(size in 0..40 * BLOCK_SIZE, written in ranges_within(40 * BLOCK_SIZE)) {
        let mut map = SegmentMap::new(size).unwrap();
        for range in &written {
            map.mark_complete(range.clone());
        }
        let missing = map.missing();

        let missing_bytes: u64 = missing.iter().map(|range| range.end - range.start).sum();
        prop_assert_eq!(missing_bytes + map.completed_bytes(), size);
        for pair in missing.windows(2) {
            prop_assert!(pair[0].end < pair[1].start, "missing ranges are sorted and apart: {:?}", missing);
        }
        for range in &missing {
            prop_assert!(range.start < range.end && is_boundary(range.start, size) && is_boundary(range.end, size));
        }
    }

    #[test]
    fn marking_only_counts_whole_blocks(size in 1..40 * BLOCK_SIZE, written in ranges_within(40 * BLOCK_SIZE)) {
        let mut map = SegmentMap::new(size).unwrap();
        for range in &written {
            map.mark_complete(range.clone());
        }

        for range in map.missing() {
            let mut probe = map.clone();
            probe.mark_complete(range.clone());
            prop_assert_eq!(probe.completed_bytes(), map.completed_bytes() + (range.end - range.start));
        }
        let covered: u64 = written.iter().map(|range| range.end.min(size).saturating_sub(range.start)).sum();
        prop_assert!(map.completed_bytes() <= covered);
    }

    #[test]
    fn maps_survive_encoding(size in 0..400 * BLOCK_SIZE, written in ranges_within(400 * BLOCK_SIZE)) {
        let mut map = SegmentMap::new(size).unwrap();
        for range in written {
            map.mark_complete(range);
        }

        prop_assert_eq!(SegmentMap::decode(size, &map.encode()).unwrap(), map);
    }

    #[test]
    fn failed_blocks_survive_encoding(size in 1..400 * BLOCK_SIZE, written in ranges_within(400 * BLOCK_SIZE), failed in ranges_within(400 * BLOCK_SIZE)) {
        let mut map = SegmentMap::new(size).unwrap();
        for range in written {
            map.mark_complete(range);
        }
        for range in failed {
            map.mark_failed(range);
        }

        prop_assert_eq!(SegmentMap::decode(size, &map.encode()).unwrap(), map);
    }

    #[test]
    fn failing_a_range_flags_only_its_blocks_that_are_not_complete(size in 1..40 * BLOCK_SIZE, failed in (0..40 * BLOCK_SIZE, 1..4 * BLOCK_SIZE)) {
        let start = failed.0.min(size - 1);
        let end = (start + failed.1).min(size);
        let mut map = SegmentMap::new(size).unwrap();
        map.mark_complete(0..size);
        map.mark_failed(start..end);
        prop_assert!(map.is_complete(), "a complete block was dropped");
        prop_assert!(map.failed().is_empty());

        let mut map = SegmentMap::new(size).unwrap();
        map.mark_complete(0..start);
        map.mark_complete(end..size);
        let missing = map.missing();
        map.mark_failed(start..end);

        prop_assert_eq!(map.missing(), missing.clone());
        prop_assert_eq!(map.failed(), missing.clone());
        for range in missing {
            map.mark_complete(range);
        }
        prop_assert!(map.is_complete());
        prop_assert!(map.failed().is_empty());
    }

    #[test]
    fn splits_are_block_aligned_halves(start in 0..1_000 * BLOCK_SIZE, len in 0..1_000 * BLOCK_SIZE, min_segment in 1..64 * BLOCK_SIZE) {
        let range = start..start + len;

        if let Some((kept, given)) = split(&range, min_segment) {
            prop_assert_eq!(kept.start, range.start);
            prop_assert_eq!(kept.end, given.start);
            prop_assert_eq!(given.end, range.end);
            prop_assert_eq!(given.start % BLOCK_SIZE, 0);
            prop_assert!(kept.end - kept.start >= min_segment && given.end - given.start >= min_segment);
        }
    }

    #[test]
    fn initial_plans_cover_exactly_what_is_missing(size in 0..200 * BLOCK_SIZE, written in ranges_within(200 * BLOCK_SIZE), connections in 1usize..16) {
        let mut map = SegmentMap::new(size).unwrap();
        for range in written {
            map.mark_complete(range);
        }
        let missing = map.missing();

        let plan = initial(&missing, connections, MIB);

        prop_assert!(plan.len() <= connections.max(missing.len()));
        let planned: u64 = plan.iter().map(|range| range.end - range.start).sum();
        let wanted: u64 = missing.iter().map(|range| range.end - range.start).sum();
        prop_assert_eq!(planned, wanted);
        let mut sorted = plan.clone();
        sorted.sort_by_key(|range| range.start);
        for pair in sorted.windows(2) {
            prop_assert!(pair[0].end <= pair[1].start);
        }
    }
}

#[test]
fn a_large_download_opens_one_range_per_connection() {
    let plan = initial(&[0..100 * MIB], 8, MIB);

    assert_eq!(plan.len(), 8);
    assert_eq!(plan.first().map(|range| range.start), Some(0));
    assert_eq!(plan.last().map(|range| range.end), Some(100 * MIB));
}

#[test]
fn a_small_download_stays_on_fewer_connections() {
    assert_eq!(initial(&[0..3 * MIB], 8, MIB).len(), 2);
    assert_eq!(initial(&[0..MIB], 8, MIB), vec![0..MIB]);
}

#[test]
fn the_last_block_may_be_short() {
    let size = 3 * BLOCK_SIZE + 10;
    let mut map = SegmentMap::new(size).unwrap();

    map.mark_complete(3 * BLOCK_SIZE..size);

    assert_eq!(map.completed_bytes(), 10);
    assert_eq!(map.missing(), vec![0..3 * BLOCK_SIZE]);
    map.mark_complete(0..3 * BLOCK_SIZE);
    assert!(map.is_complete());
}

#[test]
fn counts_label_complete_in_flight_and_total_blocks() {
    let mut map = SegmentMap::new(10 * BLOCK_SIZE).unwrap();
    map.mark_complete(0..4 * BLOCK_SIZE);

    let counts = map.counts(&[
        2 * BLOCK_SIZE..5 * BLOCK_SIZE + 1,
        9 * BLOCK_SIZE..20 * BLOCK_SIZE,
    ]);

    assert_eq!(
        counts,
        Counts {
            complete: 4,
            in_progress: 3,
            total: 10
        }
    );
}

#[test]
fn decoding_refuses_damage_and_blocks_past_the_end() {
    let mut map = SegmentMap::new(10 * BLOCK_SIZE).unwrap();
    map.mark_complete(0..10 * BLOCK_SIZE);
    let encoded = map.encode();

    assert!(matches!(
        SegmentMap::decode(10 * BLOCK_SIZE, b"nope"),
        Err(SegmentMapError::Corrupt(_))
    ));
    assert_eq!(
        SegmentMap::decode(5 * BLOCK_SIZE, &encoded),
        Err(SegmentMapError::BlockOutOfRange {
            block: 9,
            block_count: 5
        })
    );
}

#[test]
fn a_map_without_failures_encodes_as_the_complete_blocks_alone() {
    let mut map = SegmentMap::new(10 * BLOCK_SIZE).unwrap();
    map.mark_complete(0..4 * BLOCK_SIZE);
    let plain = map.encode();
    map.mark_failed(BLOCK_SIZE..BLOCK_SIZE + 1);
    map.mark_complete(BLOCK_SIZE..2 * BLOCK_SIZE);

    assert_eq!(map.encode(), plain, "an older engine reads it unchanged");
}

#[test]
fn resources_beyond_the_block_index_are_refused() {
    let size = (u64::from(u32::MAX) + 1) * BLOCK_SIZE;

    assert_eq!(SegmentMap::new(size), Err(SegmentMapError::TooLarge { size }));
}

/// How engines from before failed blocks were kept read a map: the
/// complete blocks, and nothing after them.
fn decode_as_before(bytes: &[u8]) -> roaring::RoaringBitmap {
    roaring::RoaringBitmap::deserialize_from(bytes).expect("an older engine reads the map")
}

#[test]
fn an_older_engine_reads_a_map_with_failed_blocks_as_missing_them() {
    let size = 8 * BLOCK_SIZE;
    let mut map = SegmentMap::new(size).expect("map");
    map.mark_complete(0..2 * BLOCK_SIZE);
    map.mark_complete(4 * BLOCK_SIZE..size);
    map.mark_failed(2 * BLOCK_SIZE..3 * BLOCK_SIZE);

    let complete = decode_as_before(&map.encode());

    assert_eq!(complete.iter().collect::<Vec<_>>(), [0, 1, 4, 5, 6, 7]);
    assert!(!complete.contains(2), "a failed block read as complete");
}
