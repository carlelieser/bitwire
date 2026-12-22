//! How each source's origin last asked for a sign-in, so later requests
//! answer at once: the scheme, and for Digest the nonce and its count.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use http::HeaderValue;
use url::{Position, Url};
use zeroize::Zeroizing;

use bw_core::ids::SourceId;
use bw_core::request::{Credentials, Login};

use super::challenge::Challenge;
use super::digest::{self, Answer, DigestChallenge};
use super::plain;

/// At most this many sources are remembered; past it all are forgotten,
/// which costs each only one more challenge.
const MAX_SESSIONS: usize = 1024;

pub(crate) enum Session {
    Basic,
    Bearer,
    Digest {
        challenge: DigestChallenge,
        /// The nonce's uses so far.
        uses: AtomicU32,
        /// The key its answers are made with, made once with the first
        /// answer's `cnonce` (RFC 7616 §3.4.2).
        key: OnceLock<Zeroizing<String>>,
    },
}

/// Names the scheme only: a Digest session holds a key as good as the
/// password.
impl fmt::Debug for Session {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = match self {
            Self::Basic => "Basic",
            Self::Bearer => "Bearer",
            Self::Digest { .. } => "Digest",
        };
        formatter.write_str(scheme)
    }
}

impl Session {
    /// The scheme to answer `challenges` with for `login`: Bearer for a
    /// token; for a password Digest, SHA-256 first, else Basic.
    pub fn choose(login: &Login, challenges: &[Challenge]) -> Option<Self> {
        let offers = |scheme: &str| challenges.iter().any(|challenge| challenge.scheme == scheme);
        if let Login::Bearer(_) = login {
            return offers("bearer").then_some(Self::Bearer);
        }
        let digest = challenges
            .iter()
            .filter_map(DigestChallenge::read)
            .max_by_key(|challenge| challenge.algorithm);
        match digest {
            Some(challenge) => Some(Self::Digest {
                challenge,
                uses: AtomicU32::new(0),
                key: OnceLock::new(),
            }),
            None => offers("basic").then_some(Self::Basic),
        }
    }

    /// The `Authorization` for a request to `url`, marked sensitive;
    /// `None` when the session's scheme does not fit the credentials.
    pub fn authorize(&self, credentials: &Credentials, url: &Url) -> Option<HeaderValue> {
        let value = match (self, &credentials.login) {
            (Self::Basic, login @ Login::Password { .. }) | (Self::Bearer, login @ Login::Bearer(_)) => {
                plain(login)
            }
            (Self::Digest { challenge, uses, key }, Login::Password { user_name, password }) => {
                let cnonce = cnonce();
                let key = key.get_or_init(|| {
                    digest::session_key(challenge, user_name.expose(), password.expose(), &cnonce)
                });
                let answer = Answer {
                    user_name: user_name.expose(),
                    key,
                    method: "GET",
                    uri: &url[Position::BeforePath..Position::AfterQuery],
                    cnonce: &cnonce,
                    count: uses.fetch_add(1, Ordering::Relaxed).wrapping_add(1),
                };
                digest::authorization(challenge, &answer)
            }
            _ => return None,
        };
        let mut header = HeaderValue::from_str(&value).ok()?;
        header.set_sensitive(true);
        Some(header)
    }
}

/// 128 random bits in hex.
fn cnonce() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("the system has a source of randomness");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

type Key = (SourceId, String);

#[derive(Debug, Default)]
pub(crate) struct Sessions {
    by_source: Mutex<HashMap<Key, Arc<Session>>>,
}

impl Sessions {
    pub fn get(&self, source: SourceId, url: &Url) -> Option<Arc<Session>> {
        let sessions = self.by_source.lock().expect("sessions lock");
        sessions.get(&key(source, url)).cloned()
    }

    /// Forgets every origin's session of `source`, whose attempt ended.
    pub fn forget(&self, source: SourceId) {
        let mut sessions = self.by_source.lock().expect("sessions lock");
        sessions.retain(|(kept, _), _| *kept != source);
    }

    pub fn put(&self, source: SourceId, url: &Url, session: Session) -> Arc<Session> {
        let session = Arc::new(session);
        let mut sessions = self.by_source.lock().expect("sessions lock");
        if sessions.len() >= MAX_SESSIONS {
            sessions.clear();
        }
        sessions.insert(key(source, url), Arc::clone(&session));
        session
    }
}

fn key(source: SourceId, url: &Url) -> Key {
    (source, url.origin().ascii_serialization())
}
