//! A path that asks for a sign-in before serving it: Basic, Digest (RFC
//! 7616, `qop=auth`), or Bearer. A Digest nonce answers a set number of
//! requests, each with a count it has not seen; past that, the server
//! names a new nonce and calls the old one stale.

use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use md5::Md5;
use sha2::{Digest as _, Sha256};

/// A way the server asks to be signed in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Basic,
    DigestMd5,
    DigestSha256,
    Bearer,
}

/// What a protected path asks for and takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignIn {
    pub realm: String,
    /// The challenges offered, in order, each on a line of its own.
    pub schemes: Vec<Scheme>,
    pub user_name: String,
    pub password: String,
    pub token: String,
    /// How many requests one Digest nonce answers; `None` for no limit.
    pub nonce_uses: Option<u32>,
    /// How many right Digest answers are refused first, each with a new
    /// nonce and the old one called stale, as when it expired on the way.
    pub stale_answers: u32,
}

impl SignIn {
    /// Offers `schemes` for the user `user` with password `secret`, which
    /// is also the bearer token.
    pub fn new(schemes: &[Scheme], user: &str, secret: &str) -> Self {
        Self {
            realm: "files@example.test".to_owned(),
            schemes: schemes.to_vec(),
            user_name: user.to_owned(),
            password: secret.to_owned(),
            token: secret.to_owned(),
            nonce_uses: None,
            stale_answers: 0,
        }
    }
}

/// A protected path's sign-in and the state of its Digest nonce.
#[derive(Debug)]
pub(super) struct Guard {
    sign_in: SignIn,
    nonce: u32,
    uses: u32,
    counts: HashSet<String>,
    stale_left: u32,
}

/// What the server does with a request to a protected path.
pub(super) enum Verdict {
    Pass,
    /// Answer `401` with these `WWW-Authenticate` lines.
    Challenge(Vec<String>),
}

impl Guard {
    /// The `WWW-Authenticate` lines to answer `401` with, when the request
    /// with `authorization` for `target` is not signed in.
    pub(super) fn turns_away(&mut self, authorization: Option<&str>, target: &str) -> Option<Vec<String>> {
        match self.check(authorization, target) {
            Verdict::Challenge(lines) => Some(lines),
            Verdict::Pass => None,
        }
    }

    pub fn new(sign_in: SignIn) -> Self {
        Self {
            stale_left: sign_in.stale_answers,
            sign_in,
            nonce: 1,
            uses: 0,
            counts: HashSet::new(),
        }
    }

    /// Lets a request whose `Authorization` signs in through.
    pub fn check(&mut self, authorization: Option<&str>, uri: &str) -> Verdict {
        let Some((scheme, rest)) = authorization.and_then(|value| value.split_once(' ')) else {
            return self.challenge(false);
        };
        let is_pass = match scheme.to_ascii_lowercase().as_str() {
            "basic" => self.offers(Scheme::Basic) && self.is_basic(rest),
            "bearer" => self.offers(Scheme::Bearer) && rest == self.sign_in.token,
            "digest" => return self.check_digest(rest, uri),
            _ => false,
        };
        if is_pass {
            return Verdict::Pass;
        }
        self.challenge(false)
    }

    fn offers(&self, scheme: Scheme) -> bool {
        self.sign_in.schemes.contains(&scheme)
    }

    fn is_basic(&self, encoded: &str) -> bool {
        let expected = format!("{}:{}", self.sign_in.user_name, self.sign_in.password);
        STANDARD
            .decode(encoded)
            .is_ok_and(|pair| pair == expected.as_bytes())
    }

    fn check_digest(&mut self, rest: &str, uri: &str) -> Verdict {
        let params = digest_params(rest);
        let param = |name: &str| {
            params
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let nonce = self.nonce_text();
        if param("nonce") != Some(nonce.as_str()) {
            return self.challenge(param("nonce").is_some());
        }
        let count = param("nc").unwrap_or_default().to_owned();
        let algorithm = param("algorithm").unwrap_or("MD5").to_ascii_uppercase();
        let is_offered = match algorithm.as_str() {
            "MD5" => self.offers(Scheme::DigestMd5),
            "SHA-256" => self.offers(Scheme::DigestSha256),
            _ => false,
        };
        let expected = self.digest_response(&algorithm, &count, param("cnonce").unwrap_or_default(), uri);
        let is_right = param("username") == Some(self.sign_in.user_name.as_str())
            && param("uri") == Some(uri)
            && param("response") == Some(expected.as_str());
        let is_accepted = is_offered && is_right;
        if !is_accepted || !self.counts.insert(count) {
            return self.challenge(false);
        }
        if self.stale_left > 0 {
            self.stale_left -= 1;
            self.renew();
            return self.challenge(true);
        }
        self.uses += 1;
        if Some(self.uses) == self.sign_in.nonce_uses {
            self.renew();
        }
        Verdict::Pass
    }

    fn renew(&mut self) {
        self.nonce += 1;
        self.uses = 0;
        self.counts.clear();
    }

    fn digest_response(&self, algorithm: &str, count: &str, cnonce: &str, uri: &str) -> String {
        let hash = |text: String| match algorithm {
            "SHA-256" => hex(&Sha256::digest(text.as_bytes())),
            _ => hex(&Md5::digest(text.as_bytes())),
        };
        let SignIn {
            user_name,
            realm,
            password,
            ..
        } = &self.sign_in;
        let first = hash(format!("{user_name}:{realm}:{password}"));
        let second = hash(format!("GET:{uri}"));
        hash(format!(
            "{first}:{}:{count}:{cnonce}:auth:{second}",
            self.nonce_text()
        ))
    }

    fn nonce_text(&self) -> String {
        format!("nonce-{}", self.nonce)
    }

    fn challenge(&self, is_stale: bool) -> Verdict {
        let realm = &self.sign_in.realm;
        let nonce = self.nonce_text();
        let stale = if is_stale { ", stale=true" } else { "" };
        let digest = |algorithm: &str| {
            format!(
                r#"Digest realm="{realm}", qop="auth", algorithm={algorithm}, nonce="{nonce}", opaque="o"{stale}"#
            )
        };
        let lines = self.sign_in.schemes.iter().map(|scheme| match scheme {
            Scheme::Basic => format!(r#"Basic realm="{realm}", charset="UTF-8""#),
            Scheme::DigestMd5 => digest("MD5"),
            Scheme::DigestSha256 => digest("SHA-256"),
            Scheme::Bearer => format!(r#"Bearer realm="{realm}""#),
        });
        Verdict::Challenge(lines.collect())
    }
}

/// The parameters of a Digest answer, names and values as sent, quotes removed.
fn digest_params(text: &str) -> Vec<(String, String)> {
    let mut params = Vec::new();
    let mut rest = text;
    while let Some((name, after)) = rest.split_once('=') {
        let name = name.trim_start_matches([',', ' ']).trim().to_owned();
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => after.split_once(',').unwrap_or((after, "")),
        };
        params.push((name, value.to_owned()));
        rest = next;
    }
    params
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
