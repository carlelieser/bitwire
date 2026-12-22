//! How each source's origin last asked for a sign-in, so later requests
//! answer at once: the scheme, and for Digest the nonce and its count.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use http::HeaderValue;
use url::{Position, Url};

use bw_core::ids::SourceId;
use bw_core::request::{Credentials, Login};

use super::challenge::Challenge;
use super::digest::{self, Answer, DigestChallenge};
use super::plain;

/// At most this many sources are remembered; past it all are forgotten,
/// which costs each only one more challenge.
const MAX_SESSIONS: usize = 1024;

#[derive(Debug)]
pub(crate) enum Session {
    Basic,
    Bearer,
    Digest {
        challenge: DigestChallenge,
        /// The nonce's uses so far.
        uses: AtomicU32,
    },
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
            (Self::Digest { challenge, uses }, Login::Password { user_name, password }) => {
                let answer = Answer {
                    user_name: user_name.expose(),
                    password: password.expose(),
                    method: "GET",
                    uri: &url[Position::BeforePath..Position::AfterQuery],
                    cnonce: &cnonce(),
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
