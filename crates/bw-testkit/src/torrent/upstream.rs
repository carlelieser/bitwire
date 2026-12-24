//! Torrents from libtorrent's own tests, with the hashes its tests assert,
//! as vectors no code of this repository produced. Copied byte for byte
//! from `test/test_torrents/` of libtorrent at tag `v2.0.11` (commit
//! 9d7443f467147d1784fb7516d2a882db1abb5a8b), under libtorrent's
//! BSD-3-Clause licence (`fixtures/libtorrent/LICENSE`). The hashes are
//! those `test/test_torrent_info.cpp` of the same commit expects.

/// A vector: the torrent's bytes and what libtorrent says of it.
pub struct Upstream {
    pub name: &'static str,
    pub bytes: &'static [u8],
    /// The v1 info hash, where libtorrent's tests state one.
    pub v1: Option<&'static str>,
    /// The v2 info hash, where libtorrent's tests state one.
    pub v2: Option<&'static str>,
    /// The `pieces root` of its one file, where libtorrent's tests state one.
    pub root: Option<&'static str>,
}

/// A v1 torrent of two files named `..` (its name is the info hash
/// libtorrent falls back to).
pub const INVALID_NAME_2: Upstream = Upstream {
    name: "invalid_name2.torrent",
    bytes: include_bytes!("../../fixtures/libtorrent/invalid_name2.torrent"),
    v1: Some("b61560c2918f463768cd122b6d2fdd47b77bdb35"),
    v2: None,
    root: None,
};

/// A hybrid torrent of one 64 KiB file of zeros, `test64K`, in one piece.
pub const HYBRID_ONE_PIECE: Upstream = Upstream {
    name: "v2.torrent",
    bytes: include_bytes!("../../fixtures/libtorrent/v2.torrent"),
    v1: None,
    v2: Some("597b180c1a170a585dfc5e85d834d69013ceda174b8f357d5bb1a0ca509faf0a"),
    root: Some("60aae9c7b428f87e0713e88229e18f0adf12cd7b22a0dd8a92bb2485eb7af242"),
};

/// A hybrid torrent of one 1 MiB file of zeros, `test1MB`, in 64 KiB pieces.
pub const HYBRID_MANY_PIECES: Upstream = Upstream {
    name: "v2_multipiece_file.torrent",
    bytes: include_bytes!("../../fixtures/libtorrent/v2_multipiece_file.torrent"),
    v1: None,
    v2: Some("108ac2c3718ce722e6896edc56c4afa98f1d711ecaace7aad74fca418ebd03de"),
    root: Some("515ea9181744b817744ded9d2e8e9dc6a8450c0b0c52e24b5077f302ffbd9008"),
};

/// The same file as a v2-only torrent.
pub const V2_ONLY: Upstream = Upstream {
    name: "v2_only.torrent",
    bytes: include_bytes!("../../fixtures/libtorrent/v2_only.torrent"),
    v1: None,
    v2: Some("95e04d0c4bad94ab206efa884666fd89777dbe4f7bd9945af1829037a85c6192"),
    root: Some("515ea9181744b817744ded9d2e8e9dc6a8450c0b0c52e24b5077f302ffbd9008"),
};

/// A padded hybrid torrent of several files in 512 KiB pieces; libtorrent's
/// tests state no hash for it, only that it loads as v1 and v2.
pub const HYBRID_PADDED: Upstream = Upstream {
    name: "v2_hybrid.torrent",
    bytes: include_bytes!("../../fixtures/libtorrent/v2_hybrid.torrent"),
    v1: None,
    v2: None,
    root: None,
};

pub const ALL: [Upstream; 5] = [
    INVALID_NAME_2,
    HYBRID_ONE_PIECE,
    HYBRID_MANY_PIECES,
    V2_ONLY,
    HYBRID_PADDED,
];
