//! Every C++ function behind this bridge is `noexcept`, and every Rust
//! function libtorrent calls never panics or blocks. Calls that wait on the
//! network thread run on the blocking pool.

// The bridge's generated glue is `unsafe` by nature; the `unsafe impl`s
// below state why each type may cross threads.
#![allow(unsafe_code)]

pub use bridge::*;

use crate::host::Host;

#[cxx::bridge(namespace = "bitwire")]
mod bridge {
    struct SessionConfig {
        listen_interfaces: String,
        outgoing_interfaces: String,
        /// The peer id's prefix; libtorrent draws the rest at random.
        peer_fingerprint: String,
        user_agent: String,
        client_name: String,
        is_dht: bool,
        is_lsd: bool,
        is_local_peers: bool,
        refused_addresses: Vec<AddressSpan>,
        dht_bootstrap_nodes: String,
        is_utp: bool,
        is_tcp: bool,
        connections_limit: i32,
        alert_queue_size: i32,
        max_queued_disk_bytes: i32,
        max_torrent_bytes: i32,
        max_pieces: i32,
        max_decode_depth: i32,
        max_decode_tokens: i32,
    }

    struct AddressSpan {
        first: [u8; 16],
        last: [u8; 16],
        is_v4: bool,
    }

    /// A peer's address: an IPv4 address in the first four bytes, or IPv6.
    struct Endpoint {
        address: [u8; 16],
        is_v4: bool,
        port: u16,
    }

    /// `torrent` is empty to join for metadata by `v1`/`v2` alone.
    struct AddTorrent {
        torrent: Vec<u8>,
        v1: Vec<u8>,
        v2: Vec<u8>,
        have: Vec<u8>,
        priorities: Vec<u8>,
        /// The core's reading of `torrent`, which libtorrent's must match.
        shape: TorrentShape,
        peers: Vec<Endpoint>,
        is_private: bool,
        is_discovery_allowed: bool,
    }

    /// All zero and empty for a magnet.
    struct TorrentShape {
        piece_length: u64,
        piece_count: u64,
        files: Vec<FileShape>,
    }

    struct FileShape {
        size: u64,
        offset: u64,
    }

    #[cfg(feature = "test-support")]
    struct DiscoveryFlags {
        is_found: bool,
        is_dht: bool,
        is_pex: bool,
        is_lsd: bool,
    }

    struct AddResult {
        id: u32,
        error: String,
    }

    /// -1 is no limit.
    struct Limits {
        download: i32,
        upload: i32,
        is_download_off: bool,
    }

    enum AlertKind {
        Metadata,
        PieceFinished,
        HashFailed,
        Stats,
        TorrentError,
        Dropped,
        Removed,
        PeerBlocked,
    }

    struct TorrentStats {
        downloaded: i64,
        uploaded: i64,
        download_rate: i32,
        upload_rate: i32,
        peers: i32,
        seeds: i32,
    }

    struct AlertRecord {
        kind: AlertKind,
        torrent: u32,
        piece: i32,
        message: String,
        stats: TorrentStats,
    }

    enum DiskErrorCode {
        None,
        NoSpace,
        PermissionDenied,
        NotFound,
        Other,
        Stopped,
    }

    /// `len` is a read's length, or for a hash the number of v2 blocks.
    struct DiskRequest {
        id: u64,
        piece: u32,
        offset: u32,
        len: u32,
        is_v1_hash: bool,
        is_flushing: bool,
    }

    struct ReadDone {
        id: u64,
        data: Vec<u8>,
        error: DiskErrorCode,
    }

    struct WriteDone {
        id: u64,
        error: DiskErrorCode,
    }

    /// `v1` is 20 bytes or empty; `v2` 32 bytes per block hashed.
    struct HashDone {
        id: u64,
        v1: Vec<u8>,
        v2: Vec<u8>,
        error: DiskErrorCode,
    }

    extern "Rust" {
        type Host;

        fn bind_disk(self: &Host, core: SharedPtr<DiskCore>);
        /// `info_hash` is the v1 hash, or the v2 hash cut to 20 bytes.
        fn attach(self: &Host, storage: u32, info_hash: &[u8]) -> bool;
        fn detach(self: &Host, storage: u32);
        fn read(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn write(self: &Host, storage: u32, job: DiskRequest, data: &[u8]) -> bool;
        fn hash(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn block_hash(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn fence(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn wake(self: &Host);
    }

    unsafe extern "C++" {
        include!("bw-adapter-torrent/cpp/bridge.h");

        type Session;
        type SessionProxy;
        type DiskCore;

        fn libtorrent_version() -> String;

        /// Binds its listen sockets, so call it on the blocking pool.
        fn start_session(config: &SessionConfig, host: Box<Host>, error: &mut String) -> UniquePtr<Session>;
        fn add_torrent(self: &Session, torrent: &AddTorrent) -> AddResult;
        fn remove_torrent(self: &Session, id: u32);
        fn set_limits(self: &Session, id: u32, limits: &Limits);
        fn set_priorities(self: &Session, id: u32, priorities: &[u8]);
        fn connect_peers(self: &Session, id: u32, peers: &[Endpoint]);
        fn set_local_peers(self: &Session, id: u32, is_allowed: bool);
        fn allow_discovery(self: &Session, id: u32) -> bool;
        /// `false` when it could not be asked, for want of memory.
        fn pause_torrent(self: &Session, id: u32) -> bool;
        fn post_updates(self: &Session);
        fn pop_alerts(self: &Session) -> Vec<AlertRecord>;
        fn have_pieces(self: &Session, id: u32) -> Vec<u8>;
        fn metadata(self: &Session, id: u32) -> Vec<u8>;
        fn listen_port(self: &Session) -> u16;
        #[cfg(feature = "test-support")]
        fn test_discovery(self: &Session, id: u32) -> DiscoveryFlags;
        #[cfg(feature = "test-support")]
        fn test_refused(self: &Session, addresses: &[Endpoint]) -> Vec<bool>;
        fn shutdown(session: UniquePtr<Session>) -> UniquePtr<SessionProxy>;

        fn complete_read(self: &DiskCore, done: &ReadDone);
        fn complete_write(self: &DiskCore, done: &WriteDone);
        fn complete_hash(self: &DiskCore, done: &HashDone);
        fn complete_block_hash(self: &DiskCore, done: &HashDone);
        fn complete_fence(self: &DiskCore, id: u64);
    }
}

// SAFETY: every method calls only libtorrent's thread-safe handles; the
// handle table is behind a mutex, and `pop_alerts` holds another until every
// alert is copied out, since the next pop frees them.
unsafe impl Send for Session {}
// SAFETY: as above; no method needs exclusive access.
unsafe impl Sync for Session {}
// SAFETY: the proxy only joins the network thread when dropped, which may
// happen on any thread but the network thread itself.
unsafe impl Send for SessionProxy {}
// SAFETY: `DiskCore`'s completions lock its mutex before reading or
// changing its state, and only post to the network thread.
unsafe impl Send for DiskCore {}
// SAFETY: as above.
unsafe impl Sync for DiskCore {}
