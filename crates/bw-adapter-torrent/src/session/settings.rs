//! How a session is set up: where it listens, what it may reach, and
//! what it tells peers it is.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use bw_core::special_addresses::{AddressRange, refused_ranges};
use bw_core::torrent::limits::{DECODE, MAX_METAINFO_BYTES, MAX_PIECES};

use crate::ffi;
use crate::identity::{client_name, client_prefix, user_agent};

/// How a session reaches peers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Where it listens; port 0 lets the system pick.
    pub listen: Vec<SocketAddr>,
    /// The interface outgoing connections are bound to (F-2.10 "Binding");
    /// `None` is any. Kept for the binding feature, which no caller sets yet.
    pub outgoing_interface: Option<String>,
    pub is_dht: bool,
    /// Local Service Discovery; it finds only local peers, so it runs only
    /// with `is_local_peers`.
    pub is_lsd: bool,
    /// Whether peers at loopback, link-local, and private-network addresses
    /// are dialled and accepted (F-2.10 "Peer addresses"); a torrent may
    /// allow them for itself (`AddTorrent::is_local_peers`).
    pub is_local_peers: bool,
    pub is_utp: bool,
    pub is_tcp: bool,
    pub connections_limit: u32,
    /// Alerts libtorrent holds before it drops some; the session then
    /// derives what it lost from libtorrent's state.
    pub alert_queue_size: u32,
    /// Bytes written but not yet on disk, above which peers wait.
    pub max_queued_disk_bytes: u32,
    /// How often `alerts` reports a tick, whether or not libtorrent posted
    /// anything: the pace of stats, and what bounds every wait.
    pub tick: Duration,
    /// Reads a torrent holds while its uploading is off; past it, the
    /// oldest is refused. Each held read keeps its peer's connection in
    /// memory, closed or not, so this bounds what a stopped upload costs.
    pub max_held_reads: usize,
}

/// The DHT's bootstrap nodes (F-2.10 "DHT").
pub const DHT_BOOTSTRAP: &str = "router.bittorrent.com:6881,dht.transmissionbt.com:6881,router.utorrent.com:6881,dht.libtorrent.org:25401";

impl Settings {
    /// A swarm on the internet (F-2.10): every interface at `port` (0
    /// lets the system pick), the DHT, and public peers only.
    pub fn public(port: u16) -> Self {
        Self {
            listen: vec![
                SocketAddr::from(([0, 0, 0, 0], port)),
                SocketAddr::from(([0_u16; 8], port)),
            ],
            is_dht: true,
            is_local_peers: false,
            ..Self::loopback()
        }
    }

    /// One address of this machine, no discovery: peers come only from
    /// the caller.
    pub fn loopback() -> Self {
        Self {
            listen: vec![SocketAddr::from(([127, 0, 0, 1], 0))],
            outgoing_interface: None,
            is_dht: false,
            is_lsd: false,
            is_local_peers: true,
            is_utp: true,
            is_tcp: true,
            connections_limit: 200,
            alert_queue_size: 4096,
            max_queued_disk_bytes: 4 * 1024 * 1024,
            tick: Duration::from_millis(100),
            max_held_reads: 256,
        }
    }

    pub(super) fn config(&self) -> ffi::SessionConfig {
        let listen = self
            .listen
            .iter()
            .map(|address| match address {
                SocketAddr::V4(v4) => format!("{}:{}", v4.ip(), v4.port()),
                SocketAddr::V6(v6) => format!("[{}]:{}", v6.ip(), v6.port()),
            })
            .collect::<Vec<_>>()
            .join(",");
        let clamp = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
        ffi::SessionConfig {
            listen_interfaces: listen,
            outgoing_interfaces: self.outgoing_interface.clone().unwrap_or_default(),
            peer_fingerprint: client_prefix().to_owned(),
            user_agent: user_agent(),
            client_name: client_name(),
            is_dht: self.is_dht,
            is_lsd: self.is_lsd && self.is_local_peers,
            is_local_peers: self.is_local_peers,
            refused_addresses: refused_ranges().iter().map(span).collect(),
            dht_bootstrap_nodes: DHT_BOOTSTRAP.to_owned(),
            is_utp: self.is_utp,
            is_tcp: self.is_tcp,
            connections_limit: clamp(self.connections_limit),
            alert_queue_size: clamp(self.alert_queue_size),
            max_queued_disk_bytes: clamp(self.max_queued_disk_bytes),
            max_torrent_bytes: clamp(u32::try_from(MAX_METAINFO_BYTES).unwrap_or(u32::MAX)),
            max_pieces: clamp(u32::try_from(MAX_PIECES).unwrap_or(u32::MAX)),
            max_decode_depth: clamp(u32::try_from(DECODE.max_depth).unwrap_or(u32::MAX)),
            // libtorrent counts a dictionary's keys as tokens too.
            max_decode_tokens: clamp(u32::try_from(DECODE.max_values.saturating_mul(2)).unwrap_or(u32::MAX)),
        }
    }
}

fn span(range: &AddressRange) -> ffi::AddressSpan {
    ffi::AddressSpan {
        first: bytes(range.first),
        last: bytes(range.last),
        is_v4: range.first.is_ipv4(),
    }
}

/// An address laid out as `ffi::Endpoint` holds one.
fn bytes(address: IpAddr) -> [u8; 16] {
    let mut out = [0; 16];
    match address {
        IpAddr::V4(v4) => out[..4].copy_from_slice(&v4.octets()),
        IpAddr::V6(v6) => out.copy_from_slice(&v6.octets()),
    }
    out
}
