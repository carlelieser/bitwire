//! Checking a Digest answer (RFC 7616) the way a server does.

use md5::Md5;
use sha2::{Digest as _, Sha256};

use super::SignIn;

/// What one Digest answer gave beside the sign-in's own values.
pub(super) struct Answer<'a> {
    pub algorithm: &'a str,
    pub nonce: &'a str,
    pub count: &'a str,
    pub cnonce: &'a str,
    pub uri: &'a str,
}

/// The `response` a right answer carries.
pub(super) fn response(sign_in: &SignIn, answer: &Answer<'_>) -> String {
    let hash = |text: String| match answer.algorithm {
        "SHA-256" => hex(&Sha256::digest(text.as_bytes())),
        _ => hex(&Md5::digest(text.as_bytes())),
    };
    let SignIn {
        user_name,
        realm,
        password,
        ..
    } = sign_in;
    let first = hash(format!("{user_name}:{realm}:{password}"));
    let second = hash(format!("GET:{}", answer.uri));
    let Answer {
        nonce, count, cnonce, ..
    } = answer;
    hash(format!("{first}:{nonce}:{count}:{cnonce}:auth:{second}"))
}

/// The parameters of a Digest answer, names and values as sent, quotes removed.
pub(super) fn digest_params(text: &str) -> Vec<(String, String)> {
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
