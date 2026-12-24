//! Torrents whose pieces two written files share, for the part store's
//! tests.

use bw_core::torrent::Metainfo;
use bw_testkit::torrent::{TorrentBuilder, Version};

/// Files of 20,000 bytes meet in pieces 1, 2, 3, 4 and 6.
pub fn five_shared() -> Metainfo {
    let builder = (0..6u8).fold(TorrentBuilder::new("t", Version::V1), |builder, file| {
        builder.file(&[format!("{file}").as_str()], vec![file; 20_000])
    });
    Metainfo::parse(&builder.build()).expect("parses")
}
