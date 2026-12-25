//! Only a tracker's origin is shown: a private tracker's path or query
//! holds the person's passkey.

use bw_core::torrent::announce::{AnnounceReply, MAX_MESSAGE_CHARS, TrackerError, TrackerErrorKind};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackerView {
    pub origin: String,
    pub tier: usize,
    pub last: Option<TrackerOutcome>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackerOutcome {
    Answered {
        peers: usize,
        seeders: Option<u32>,
        leechers: Option<u32>,
        warning: Option<String>,
    },
    Failed {
        kind: TrackerErrorKind,
        message: String,
    },
}

impl TrackerOutcome {
    pub(super) fn of(result: &Result<AnnounceReply, TrackerError>) -> Self {
        match result {
            Ok(reply) => Self::Answered {
                peers: reply.peers.len(),
                seeders: reply.seeders,
                leechers: reply.leechers,
                warning: reply.warning.as_deref().map(shown),
            },
            Err(error) => Self::Failed {
                kind: error.kind,
                message: shown(&error.message),
            },
        }
    }
}

fn shown(text: &str) -> String {
    bw_core::text::shown_within(text, MAX_MESSAGE_CHARS)
}

pub(crate) fn origin(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}
