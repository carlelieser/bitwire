//! A tracker as it may be shown: its origin alone, since a private
//! tracker's path or query holds the person's passkey, and what it last
//! said, cleaned (FEATURES F-2.10, "Logs").

use bw_core::torrent::announce::{AnnounceReply, MAX_MESSAGE_CHARS, TrackerError, TrackerErrorKind};
use url::Url;

/// One tracker of a torrent job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackerView {
    /// `scheme://host[:port]`.
    pub origin: String,
    /// Its BEP 12 tier, the first 0.
    pub tier: usize,
    /// What it last said while the job ran; `None` before it was asked.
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

/// A tracker's text through the one cleaning rule for untrusted text.
fn shown(text: &str) -> String {
    bw_core::text::shown_within(text, MAX_MESSAGE_CHARS)
}

/// `scheme://host[:port]` of `url`, without its user, path, or query.
pub(crate) fn origin(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}
