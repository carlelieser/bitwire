//! The bounds are written out here, so changing one is seen as the decision it is.

use bw_core::torrent::limits;

#[test]
fn the_bounds_are_the_decided_numbers() {
    assert_eq!(limits::DECODE.max_values, 3_000_000);
    assert_eq!(limits::DECODE.max_depth, 100);
    assert_eq!(limits::MAX_METAINFO_BYTES, 10_000_000);
    assert_eq!(limits::MAX_PIECES, 2_097_152);
    assert_eq!(limits::MAX_PATH_COMPONENTS, 3_000_000);
    assert_eq!(limits::MAX_PATH_BYTES, 32 * 1024 * 1024);
    assert_eq!(limits::MAX_SELECTED_RANGES, 256);
}
