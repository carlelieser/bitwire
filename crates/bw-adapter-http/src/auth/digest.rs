//! HTTP Digest (RFC 7616) with `qop=auth`, or none for a server of RFC
//! 2069, over MD5 and SHA-256 and their `-sess` forms.

use md5::Md5;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use super::challenge::Challenge;

/// What an `ext-value` leaves unescaped besides letters and digits
/// (RFC 8187 §3.2.1, `attr-char`).
const ATTR_CHAR: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'!')
    .remove(b'#')
    .remove(b'$')
    .remove(b'&')
    .remove(b'+')
    .remove(b'-')
    .remove(b'.')
    .remove(b'^')
    .remove(b'_')
    .remove(b'`')
    .remove(b'|')
    .remove(b'~');

/// The most bytes Bitwire keeps of a server's realm, nonce, or opaque,
/// which it sends back with every answer.
const MAX_PARAM_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Algorithm {
    Md5,
    Md5Sess,
    Sha256,
    Sha256Sess,
}

impl Algorithm {
    fn parse(name: &str) -> Option<Self> {
        let algorithm = match name.to_ascii_uppercase().as_str() {
            "MD5" => Self::Md5,
            "MD5-SESS" => Self::Md5Sess,
            "SHA-256" => Self::Sha256,
            "SHA-256-SESS" => Self::Sha256Sess,
            _ => return None,
        };
        Some(algorithm)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Md5Sess => "MD5-sess",
            Self::Sha256 => "SHA-256",
            Self::Sha256Sess => "SHA-256-sess",
        }
    }

    fn is_session(self) -> bool {
        matches!(self, Self::Md5Sess | Self::Sha256Sess)
    }

    fn hash(self, text: &str) -> String {
        match self {
            Self::Md5 | Self::Md5Sess => hex(&Md5::digest(text.as_bytes())),
            Self::Sha256 | Self::Sha256Sess => hex(&Sha256::digest(text.as_bytes())),
        }
    }
}

/// A Digest challenge Bitwire can answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DigestChallenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    pub algorithm: Algorithm,
    /// Whether the server takes `qop=auth`; without `qop` it is of RFC 2069.
    pub has_qop: bool,
    /// The server's old nonce expired; the credentials were not wrong.
    pub is_stale: bool,
}

impl DigestChallenge {
    /// `None` for another scheme, an algorithm Bitwire lacks, a `qop`
    /// without `auth`, or a realm, nonce, or opaque past
    /// [`MAX_PARAM_BYTES`].
    pub fn read(challenge: &Challenge) -> Option<Self> {
        if challenge.scheme != "digest" {
            return None;
        }
        let algorithm = Algorithm::parse(challenge.param("algorithm").unwrap_or("MD5"))?;
        let qop = challenge.param("qop");
        let has_qop = qop.is_some();
        let takes_auth = qop.is_none_or(|qop| qop.split(',').any(|option| option.trim() == "auth"));
        // RFC 7616 §3.4.2 makes the session key with the client's cnonce,
        // which only an answer with `qop` carries.
        let is_session_without_qop = algorithm.is_session() && !has_qop;
        if !takes_auth || is_session_without_qop {
            return None;
        }
        let opaque = match challenge.param("opaque") {
            Some(opaque) => Some(bounded(opaque)?),
            None => None,
        };
        Some(Self {
            realm: bounded(challenge.param("realm").unwrap_or_default())?,
            nonce: bounded(challenge.param("nonce")?)?,
            opaque,
            algorithm,
            has_qop,
            is_stale: challenge
                .param("stale")
                .is_some_and(|stale| stale.eq_ignore_ascii_case("true")),
        })
    }
}

/// One answer's inputs beside the challenge.
pub(crate) struct Answer<'a> {
    pub user_name: &'a str,
    /// The session's key, from [`session_key`].
    pub key: &'a str,
    pub method: &'a str,
    /// The request target, such as `/dir/index.html?x=1`.
    pub uri: &'a str,
    pub cnonce: &'a str,
    /// The times this nonce has been used, this one included.
    pub count: u32,
}

/// The key every answer to `challenge` is made with (`A1` hashed, RFC
/// 7616 §3.4.2); a `-sess` one with the nonce and `cnonce`, the one its
/// first answer sent.
pub(crate) fn session_key(
    challenge: &DigestChallenge,
    user_name: &str,
    password: &str,
    cnonce: &str,
) -> Zeroizing<String> {
    let algorithm = challenge.algorithm;
    let secret = Zeroizing::new(format!("{user_name}:{}:{password}", challenge.realm));
    let key = Zeroizing::new(algorithm.hash(&secret));
    if !algorithm.is_session() {
        return key;
    }
    let joined = Zeroizing::new(format!("{}:{}:{cnonce}", *key, challenge.nonce));
    Zeroizing::new(algorithm.hash(&joined))
}

/// The `Authorization` value answering `challenge`.
pub(crate) fn authorization(challenge: &DigestChallenge, answer: &Answer<'_>) -> Zeroizing<String> {
    let algorithm = challenge.algorithm;
    let first = answer.key;
    let second = algorithm.hash(&format!("{}:{}", answer.method, answer.uri));
    let count = format!("{:08x}", answer.count);
    let nonce = &challenge.nonce;
    let joined = if challenge.has_qop {
        Zeroizing::new(format!("{first}:{nonce}:{count}:{}:auth:{second}", answer.cnonce))
    } else {
        Zeroizing::new(format!("{first}:{nonce}:{second}"))
    };
    let response = algorithm.hash(&joined);
    let mut header = format!(
        "Digest {}, realm={}, uri={}, algorithm={}, nonce={}",
        user_name_param(answer.user_name),
        quoted(&challenge.realm),
        quoted(answer.uri),
        algorithm.name(),
        quoted(&challenge.nonce),
    );
    if challenge.has_qop {
        header.push_str(&format!(
            ", nc={count}, cnonce={}, qop=auth",
            quoted(answer.cnonce)
        ));
    }
    header.push_str(&format!(", response=\"{response}\""));
    if let Some(opaque) = &challenge.opaque {
        header.push_str(&format!(", opaque={}", quoted(opaque)));
    }
    Zeroizing::new(header)
}

/// `username`, or `username*` in UTF-8 for a name a quoted string cannot
/// carry (RFC 7616 §3.4.4).
fn user_name_param(user_name: &str) -> String {
    if user_name.is_ascii() {
        return format!("username={}", quoted(user_name));
    }
    format!("username*=UTF-8''{}", utf8_percent_encode(user_name, ATTR_CHAR))
}

fn bounded(value: &str) -> Option<String> {
    (value.len() <= MAX_PARAM_BYTES).then(|| value.to_owned())
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The examples of RFC 7616 §3.9.1.
#[cfg(test)]
mod tests {
    use super::*;

    fn challenge(algorithm: Algorithm) -> DigestChallenge {
        DigestChallenge {
            realm: "http-auth@example.org".to_owned(),
            nonce: "7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v".to_owned(),
            opaque: Some("FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS".to_owned()),
            algorithm,
            has_qop: true,
            is_stale: false,
        }
    }

    const CNONCE: &str = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";

    fn answered(challenge: &DigestChallenge) -> Zeroizing<String> {
        let key = session_key(challenge, "Mufasa", "Circle of Life", CNONCE);
        let answer = Answer {
            user_name: "Mufasa",
            key: &key,
            method: "GET",
            uri: "/dir/index.html",
            cnonce: CNONCE,
            count: 1,
        };
        authorization(challenge, &answer)
    }

    #[test]
    fn md5_answers_as_the_rfc_does() {
        let header = answered(&challenge(Algorithm::Md5));

        assert!(
            header.contains(r#"response="8ca523f5e9506fed4657c9700eebdbec""#),
            "{}",
            *header
        );
        assert!(header.contains("nc=00000001"));
    }

    #[test]
    fn sha256_answers_as_the_rfc_does() {
        let header = answered(&challenge(Algorithm::Sha256));

        assert!(
            header.contains(r#"response="753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1""#),
            "{}",
            *header
        );
        assert!(header.contains("algorithm=SHA-256"));
    }
}
