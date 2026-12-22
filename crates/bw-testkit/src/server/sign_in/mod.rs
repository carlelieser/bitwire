//! A path that asks for a sign-in before serving it: Basic, Digest (RFC
//! 7616, with `qop=auth` or as a server of RFC 2069 without it, and the
//! `-sess` forms), or Bearer. A Digest nonce answers a set number of
//! requests, each with a count it has not seen; past that, the server
//! names a new nonce and calls the old one stale.

use std::collections::HashSet;

mod digest;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use self::digest::{Answer, OPAQUE};

/// A way the server asks to be signed in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Basic,
    DigestMd5,
    DigestSha256,
    DigestMd5Sess,
    DigestSha256Sess,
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
    /// Whether Digest asks for `qop=auth`; without it the server is of RFC
    /// 2069 and takes no `nc` or `cnonce`.
    pub has_qop: bool,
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
            has_qop: true,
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
    /// The `cnonce` of the nonce's first answer, which a `-sess` session
    /// key is made with (RFC 7616 §3.4.2).
    session_cnonce: Option<String>,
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
            session_cnonce: None,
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

    /// The pair in UTF-8, as RFC 7617 sends it.
    fn is_basic(&self, encoded: &str) -> bool {
        let expected = format!("{}:{}", self.sign_in.user_name, self.sign_in.password);
        STANDARD
            .decode(encoded)
            .is_ok_and(|pair| pair == expected.as_bytes())
    }

    fn check_digest(&mut self, rest: &str, uri: &str) -> Verdict {
        let answer = Answer::read(rest);
        let nonce = self.nonce_text();
        if answer.param("nonce") != Some(nonce.as_str()) {
            return self.challenge(answer.param("nonce").is_some());
        }
        if answer.is_session() && self.session_cnonce.is_none() {
            self.session_cnonce = answer.param("cnonce").map(ToOwned::to_owned);
        }
        let expected = answer.expected(&self.sign_in, &nonce, self.session_cnonce.as_deref());
        let is_accepted = self.offers_algorithm(&answer) && answer.is_right(&self.sign_in, uri, &expected);
        let count = answer.param("nc").unwrap_or_default().to_owned();
        let is_new_count = !self.sign_in.has_qop || self.counts.insert(count);
        if !is_accepted || !is_new_count {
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

    fn offers_algorithm(&self, answer: &Answer) -> bool {
        let scheme = match answer.algorithm().as_str() {
            "MD5" => Scheme::DigestMd5,
            "SHA-256" => Scheme::DigestSha256,
            "MD5-SESS" => Scheme::DigestMd5Sess,
            "SHA-256-SESS" => Scheme::DigestSha256Sess,
            _ => return false,
        };
        self.offers(scheme)
    }

    fn renew(&mut self) {
        self.nonce += 1;
        self.uses = 0;
        self.counts.clear();
        self.session_cnonce = None;
    }

    fn nonce_text(&self) -> String {
        format!("nonce-{}", self.nonce)
    }

    fn challenge(&self, is_stale: bool) -> Verdict {
        let realm = &self.sign_in.realm;
        let nonce = self.nonce_text();
        let stale = if is_stale { ", stale=true" } else { "" };
        let qop = if self.sign_in.has_qop {
            r#", qop="auth""#
        } else {
            ""
        };
        let digest = |algorithm: &str| {
            format!(
                r#"Digest realm="{realm}"{qop}, algorithm={algorithm}, nonce="{nonce}", opaque="{OPAQUE}"{stale}"#
            )
        };
        let lines = self.sign_in.schemes.iter().map(|scheme| match scheme {
            Scheme::Basic => format!(r#"Basic realm="{realm}", charset="UTF-8""#),
            Scheme::DigestMd5 => digest("MD5"),
            Scheme::DigestSha256 => digest("SHA-256"),
            Scheme::DigestMd5Sess => digest("MD5-sess"),
            Scheme::DigestSha256Sess => digest("SHA-256-sess"),
            Scheme::Bearer => format!(r#"Bearer realm="{realm}""#),
        });
        Verdict::Challenge(lines.collect())
    }
}
