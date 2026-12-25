use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use bw_core::special_addresses::{AddressRange, refused_ranges};
use bw_core::torrent::limits::{DECODE, MAX_METAINFO_BYTES, MAX_PIECES};

use crate::ffi;
use crate::identity::{client_name, client_prefix, user_agent};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub listen: Vec<SocketAddr>,
    /// Kept for the binding feature, which no caller sets yet.
    pub outgoing_interface: Option<String>,
    pub is_dht: bool,
    /// LSD finds only local peers, so it runs only with `is_local_peers`.
    pub is_lsd: bool,
    pub is_local_peers: bool,
    pub is_utp: bool,
    pub is_tcp: bool,
    pub connections_limit: u32,
    /// Past it the session derives what it lost from libtorrent's state.
    pub alert_queue_size: u32,
    pub max_queued_disk_bytes: u32,
    /// Paces stats and bounds every wait, whether or not libtorrent posted.
    pub tick: Duration,
    /// Each held read keeps its peer's connection in memory, so this bounds
    /// what a stopped upload costs.
    pub max_held_reads: usize,
}

pub const DHT_BOOTSTRAP: &str = "router.bittorrent.com:6881,dht.transmissionbt.com:6881,router.utorrent.com:6881,dht.libtorrent.org:25401";

impl Settings {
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

fn bytes(address: IpAddr) -> [u8; 16] {
    let mut out = [0; 16];
    match address {
        IpAddr::V4(v4) => out[..4].copy_from_slice(&v4.octets()),
        IpAddr::V6(v6) => out.copy_from_slice(&v6.octets()),
    }
    out
}
