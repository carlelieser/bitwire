//! HTTP Digest (RFC 7616) with `qop=auth`, or none for a server of RFC
//! 2069, over MD5 and SHA-256 and their `-sess` forms.

use md5::Md5;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use super::challenge::Challenge;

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
        if !takes_auth {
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
    pub password: &'a str,
    pub method: &'a str,
    /// The request target, such as `/dir/index.html?x=1`.
    pub uri: &'a str,
    pub cnonce: &'a str,
    /// The times this nonce has been used, this one included.
    pub count: u32,
}

/// The `Authorization` value answering `challenge`.
pub(crate) fn authorization(challenge: &DigestChallenge, answer: &Answer<'_>) -> Zeroizing<String> {
    let algorithm = challenge.algorithm;
    let secret = Zeroizing::new(format!(
        "{}:{}:{}",
        answer.user_name, challenge.realm, answer.password
    ));
    let mut first = Zeroizing::new(algorithm.hash(&secret));
    if algorithm.is_session() {
        first = Zeroizing::new(algorithm.hash(&format!("{}:{}:{}", *first, challenge.nonce, answer.cnonce)));
    }
    let second = algorithm.hash(&format!("{}:{}", answer.method, answer.uri));
    let count = format!("{:08x}", answer.count);
    let response = if challenge.has_qop {
        let nonce = &challenge.nonce;
        algorithm.hash(&format!(
            "{}:{nonce}:{count}:{}:auth:{second}",
            *first, answer.cnonce
        ))
    } else {
        algorithm.hash(&format!("{}:{}:{second}", *first, challenge.nonce))
    };
    let mut header = format!(
        "Digest username={}, realm={}, uri={}, algorithm={}, nonce={}",
        quoted(answer.user_name),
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

    fn answer() -> Answer<'static> {
        Answer {
            user_name: "Mufasa",
            password: "Circle of Life",
            method: "GET",
            uri: "/dir/index.html",
            cnonce: "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ",
            count: 1,
        }
    }

    #[test]
    fn md5_answers_as_the_rfc_does() {
        let header = authorization(&challenge(Algorithm::Md5), &answer());

        assert!(
            header.contains(r#"response="8ca523f5e9506fed4657c9700eebdbec""#),
            "{}",
            *header
        );
        assert!(header.contains("nc=00000001"));
    }

    #[test]
    fn sha256_answers_as_the_rfc_does() {
        let header = authorization(&challenge(Algorithm::Sha256), &answer());

        assert!(
            header.contains(r#"response="753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1""#),
            "{}",
            *header
        );
        assert!(header.contains("algorithm=SHA-256"));
    }
}
