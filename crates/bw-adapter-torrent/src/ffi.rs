//! The only place libtorrent is reached from Rust. Every C++ function
//! behind it is `noexcept`: it catches every exception and reports a
//! failure in its result, and no libtorrent type crosses. Every Rust
//! function libtorrent calls never panics and never blocks.
//!
//! Threads (ARCHITECTURE §6.3): libtorrent runs one network thread per
//! session. It calls `Host`'s disk methods and `wake` there; those only
//! queue work and return. Everything else here is called from the engine's
//! runtime. `Session`'s calls only post to the network thread, except
//! `add_torrent`, `have_pieces`, `metadata`, and `listen_port`, which wait
//! for its answer and so run on the blocking pool; dropping a
//! `SessionProxy` waits for the network thread to end, also on the
//! blocking pool. `DiskCore`'s completions may come from any thread.

// The bridge's generated glue is `unsafe` by nature; the `unsafe impl`s
// below state why each type may cross threads.
#![allow(unsafe_code)]

pub use bridge::*;

use crate::host::Host;

#[cxx::bridge(namespace = "bitwire")]
mod bridge {
    /// How a session is set up (`settings::TorrentSettings`).
    struct SessionConfig {
        listen_interfaces: String,
        /// Empty binds outgoing connections to no interface in particular.
        outgoing_interfaces: String,
        /// The peer id's prefix; libtorrent draws the rest at random.
        peer_fingerprint: String,
        /// HTTP's `User-Agent`.
        user_agent: String,
        /// The extension handshake's client name.
        client_name: String,
        is_dht: bool,
        is_lsd: bool,
        /// Whether local addresses are let through the session's filter.
        is_local_peers: bool,
        /// The addresses the session's filter refuses unless
        /// `is_local_peers`: bw-core's table, as inclusive ranges.
        refused_addresses: Vec<AddressSpan>,
        /// Used only with `is_dht`.
        dht_bootstrap_nodes: String,
        is_utp: bool,
        is_tcp: bool,
        connections_limit: i32,
        alert_queue_size: i32,
        max_queued_disk_bytes: i32,
        /// The core's bounds on a torrent (`bw_core::torrent::limits`).
        max_torrent_bytes: i32,
        max_pieces: i32,
        max_decode_depth: i32,
        max_decode_tokens: i32,
    }

    /// An inclusive range of addresses, each laid out as in `Endpoint`.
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

    /// What `add_torrent` needs. `torrent` is a bencoded dictionary with
    /// the info dictionary under `info` and, for v2, its `piece layers`;
    /// empty to join for metadata by `v1`/`v2` alone.
    struct AddTorrent {
        torrent: Vec<u8>,
        v1: Vec<u8>,
        v2: Vec<u8>,
        /// A BEP 3 bitfield of the pieces already verified.
        have: Vec<u8>,
        /// libtorrent priorities (0, 1, 4, 7) of every file but padding.
        priorities: Vec<u8>,
        /// The core's reading of `torrent`, which libtorrent's must match.
        shape: TorrentShape,
        peers: Vec<Endpoint>,
        is_private: bool,
        /// Whether DHT, PEX and LSD may be used from the start; never for a
        /// private torrent.
        is_discovery_allowed: bool,
    }

    /// Where a torrent's pieces and files lie, as the core read them; for
    /// a magnet, all zero and empty.
    struct TorrentShape {
        piece_length: u64,
        piece_count: u64,
        /// Every file but padding, in order.
        files: Vec<FileShape>,
    }

    struct FileShape {
        size: u64,
        /// Where the file starts in the torrent's piece space.
        offset: u64,
    }

    /// Which ways of finding peers libtorrent has on for a torrent;
    /// `is_found` is false for an id it does not know.
    #[cfg(feature = "test-support")]
    struct DiscoveryFlags {
        is_found: bool,
        is_dht: bool,
        is_pex: bool,
        is_lsd: bool,
    }

    /// `id` is the torrent's handle id; `error` is empty on success.
    struct AddResult {
        id: u32,
        error: String,
    }

    /// Per-torrent rates in bytes per second, -1 for no limit; with
    /// `is_download_off`, no piece is requested.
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
        /// Alerts were lost because the queue was full.
        Dropped,
        Removed,
        /// A peer was refused by the address filter or for its port.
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

    /// One alert, copied out of libtorrent's queue.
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
        /// The job was never run: its worker stopped, or it was refused.
        Stopped,
    }

    /// A disk job as libtorrent sends it. `len` is the read's length, or
    /// for a hash the number of v2 blocks; `is_v1_hash` asks a hash for the
    /// piece's SHA-1 too, and `is_flushing` a fence to flush the parts.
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

        /// The disk of the session starts; completions go to `core`.
        fn bind_disk(self: &Host, core: SharedPtr<DiskCore>);
        /// A torrent's storage opens as `storage`; `info_hash` is its v1
        /// hash, or its v2 hash cut to 20 bytes. Whether one was expected.
        fn attach(self: &Host, storage: u32, info_hash: &[u8]) -> bool;
        fn detach(self: &Host, storage: u32);
        /// Queues a job; `false` when `storage` has no worker.
        fn read(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn write(self: &Host, storage: u32, job: DiskRequest, data: &[u8]) -> bool;
        fn hash(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn block_hash(self: &Host, storage: u32, job: DiskRequest) -> bool;
        fn fence(self: &Host, storage: u32, job: DiskRequest) -> bool;
        /// Alerts are waiting.
        fn wake(self: &Host);
    }

    unsafe extern "C++" {
        include!("bw-adapter-torrent/cpp/bridge.h");

        type Session;
        type SessionProxy;
        type DiskCore;

        fn libtorrent_version() -> String;

        /// Starts a session and its network thread; null with `error` set
        /// when it cannot. Binds its listen sockets, so call it on the
        /// blocking pool.
        fn start_session(config: &SessionConfig, host: Box<Host>, error: &mut String) -> UniquePtr<Session>;
        /// Waits for the network thread.
        fn add_torrent(self: &Session, torrent: &AddTorrent) -> AddResult;
        fn remove_torrent(self: &Session, id: u32);
        fn set_limits(self: &Session, id: u32, limits: &Limits);
        fn set_priorities(self: &Session, id: u32, priorities: &[u8]);
        fn connect_peers(self: &Session, id: u32, peers: &[Endpoint]);
        /// Lets local addresses through the session's filter for one
        /// torrent, or not.
        fn set_local_peers(self: &Session, id: u32, is_allowed: bool);
        /// Lets a torrent that is not private use DHT, PEX and LSD from now
        /// on. `false` when it could not be asked, for want of memory.
        fn allow_discovery(self: &Session, id: u32) -> bool;
        /// Stops a torrent's traffic; it stays added. `false` when it could
        /// not be asked, for want of memory.
        fn pause_torrent(self: &Session, id: u32) -> bool;
        /// Asks for a `Stats` alert per torrent whose counts changed since
        /// the last call.
        fn post_updates(self: &Session);
        fn pop_alerts(self: &Session) -> Vec<AlertRecord>;
        /// The BEP 3 bitfield of the pieces libtorrent holds; waits for the
        /// network thread.
        fn have_pieces(self: &Session, id: u32) -> Vec<u8>;
        /// The info dictionary, once known; waits for the network thread.
        fn metadata(self: &Session, id: u32) -> Vec<u8>;
        /// Waits for the network thread.
        fn listen_port(self: &Session) -> u16;
        /// The torrent's own flags in libtorrent; waits for the network
        /// thread. Tests only.
        #[cfg(feature = "test-support")]
        fn test_discovery(self: &Session, id: u32) -> DiscoveryFlags;
        /// Whether the session's address filter refuses each address (its
        /// port unread); waits for the network thread. Tests only.
        #[cfg(feature = "test-support")]
        fn test_refused(self: &Session, addresses: &[Endpoint]) -> Vec<bool>;
        /// Stops the session without waiting; dropping the proxy waits for
        /// its network thread to end.
        fn shutdown(session: UniquePtr<Session>) -> UniquePtr<SessionProxy>;

        fn complete_read(self: &DiskCore, done: &ReadDone);
        fn complete_write(self: &DiskCore, done: &WriteDone);
        fn complete_hash(self: &DiskCore, done: &HashDone);
        fn complete_block_hash(self: &DiskCore, done: &HashDone);
        fn complete_fence(self: &DiskCore, id: u64);
    }
}

// SAFETY: every method of `Session` calls only libtorrent's
// `session_handle` and `torrent_handle`, which are thread-safe (they post
// to or wait on the network thread); its own handle table is behind a
// mutex, and `pop_alerts` holds another from libtorrent's pop until every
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
