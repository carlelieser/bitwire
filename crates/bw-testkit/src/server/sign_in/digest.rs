//! Checking a Digest answer (RFC 7616) the way a strict server does: the
//! `opaque` it gave back, `qop=auth` and an `nc` of eight hex digits when
//! it asked for `qop`, and none of them when it did not.

use md5::Md5;
use percent_encoding::percent_decode_str;
use sha2::{Digest as _, Sha256};

use super::SignIn;

/// The `opaque` every challenge carries.
pub(super) const OPAQUE: &str = "o";

/// The parameters of one Digest answer.
pub(super) struct Answer {
    params: Vec<(String, String)>,
}

impl Answer {
    /// Names and values as sent, quotes removed.
    pub fn read(text: &str) -> Self {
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
        Self { params }
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn algorithm(&self) -> String {
        self.param("algorithm").unwrap_or("MD5").to_ascii_uppercase()
    }

    pub fn is_session(&self) -> bool {
        self.algorithm().ends_with("-SESS")
    }

    /// Whether the answer names the user, the request's `uri`, and the
    /// server's `opaque`, takes the `qop` as asked, and gives `expected`.
    pub fn is_right(&self, sign_in: &SignIn, uri: &str, expected: &str) -> bool {
        let is_qop_right = if sign_in.has_qop {
            self.param("qop") == Some("auth") && self.param("nc").is_some_and(is_count)
        } else {
            ["qop", "nc", "cnonce"]
                .iter()
                .all(|name| self.param(name).is_none())
        };
        let is_echoed = self.param("uri") == Some(uri) && self.param("opaque") == Some(OPAQUE);
        let is_answered = self.user_name().as_deref() == Some(sign_in.user_name.as_str())
            && self.param("response") == Some(expected);
        is_qop_right && is_echoed && is_answered
    }

    /// `username`, or `username*` in UTF-8 (RFC 7616 §3.4.4).
    fn user_name(&self) -> Option<String> {
        if let Some(name) = self.param("username") {
            return Some(name.to_owned());
        }
        let encoded = self.param("username*")?.strip_prefix("UTF-8''")?;
        percent_decode_str(encoded).decode_utf8().ok().map(String::from)
    }

    /// The `response` a right answer to `nonce` carries; a `-sess` key is
    /// made with `session_cnonce`, the nonce's first.
    pub fn expected(&self, sign_in: &SignIn, nonce: &str, session_cnonce: Option<&str>) -> String {
        let algorithm = self.algorithm();
        let hash = |text: String| match algorithm.trim_end_matches("-SESS") {
            "SHA-256" => hex(&Sha256::digest(text.as_bytes())),
            _ => hex(&Md5::digest(text.as_bytes())),
        };
        let SignIn {
            user_name,
            realm,
            password,
            ..
        } = sign_in;
        let mut first = hash(format!("{user_name}:{realm}:{password}"));
        if self.is_session() {
            first = hash(format!("{first}:{nonce}:{}", session_cnonce.unwrap_or_default()));
        }
        let second = hash(format!("GET:{}", self.param("uri").unwrap_or_default()));
        if !sign_in.has_qop {
            return hash(format!("{first}:{nonce}:{second}"));
        }
        let count = self.param("nc").unwrap_or_default();
        let cnonce = self.param("cnonce").unwrap_or_default();
        hash(format!("{first}:{nonce}:{count}:{cnonce}:auth:{second}"))
    }
}

/// An `nc` of RFC 7616 §3.4: eight hex digits.
fn is_count(text: &str) -> bool {
    text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
