//! Test-only reads of libtorrent's own state (A-79): what libtorrent will
//! do, not the adapter's copy of it. Built only with the `test-support`
//! feature.

use std::net::{IpAddr, SocketAddr};

use super::request::endpoints;
use super::{Session, SessionError, TorrentId};

/// Which ways of finding peers libtorrent has on for a torrent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub is_dht: bool,
    pub is_pex: bool,
    pub is_lsd: bool,
}

impl Session {
    /// The torrent's DHT, PEX and LSD flags as libtorrent holds them.
    pub async fn discovery(&self, id: TorrentId) -> Result<Discovery, SessionError> {
        let flags = self.blocking(move |session| session.test_discovery(id.0)).await?;
        if !flags.is_found {
            return Err(SessionError(format!(
                "read the flags of torrent {}: no such torrent",
                id.0
            )));
        }
        Ok(Discovery {
            is_dht: flags.is_dht,
            is_pex: flags.is_pex,
            is_lsd: flags.is_lsd,
        })
    }

    /// Whether the session's address filter refuses each address.
    pub async fn refuses(&self, addresses: &[IpAddr]) -> Result<Vec<bool>, SessionError> {
        let peers: Vec<SocketAddr> = addresses
            .iter()
            .map(|address| SocketAddr::new(*address, 0))
            .collect();
        let count = peers.len();
        let refused: Vec<bool> = self
            .blocking(move |session| session.test_refused(&endpoints(&peers)).into_iter().collect())
            .await?;
        if refused.len() != count {
            return Err(SessionError(format!(
                "read the address filter for {count} addresses: it answered {}",
                refused.len()
            )));
        }
        Ok(refused)
    }
}
