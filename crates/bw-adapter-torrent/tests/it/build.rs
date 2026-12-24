//! The feature links the pinned libtorrent.

#[test]
fn the_adapter_links_the_pinned_libtorrent() {
    assert_eq!(bw_adapter_torrent::libtorrent_version(), "2.0.16.0");
}
