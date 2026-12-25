use url::Url;

use crate::checksum::{Algorithm, Checksum, ChecksumOrigin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sibling {
    Suffix(&'static str),
    InFolder(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sidecar {
    pub sibling: Sibling,
    pub algorithm: Algorithm,
    pub tag: &'static str,
    pub max_bytes: u64,
}

pub const SIDECARS: [Sidecar; 2] = [
    Sidecar {
        sibling: Sibling::Suffix(".sha256"),
        algorithm: Algorithm::Sha256,
        tag: "SHA256",
        max_bytes: 64 * 1024,
    },
    Sidecar {
        sibling: Sibling::InFolder("SHA256SUMS"),
        algorithm: Algorithm::Sha256,
        tag: "SHA256",
        max_bytes: 1024 * 1024,
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Published {
    pub checksum: Checksum,
    pub url: Url,
}

impl Sidecar {
    pub fn url_for(&self, url: &Url) -> Option<Url> {
        file_name(url)?;
        let mut sibling = url.clone();
        sibling.set_query(None);
        sibling.set_fragment(None);
        match self.sibling {
            Sibling::Suffix(suffix) => {
                let path = format!("{}{suffix}", sibling.path());
                sibling.set_path(&path);
                Some(sibling)
            }
            Sibling::InFolder(name) => sibling.join(name).ok(),
        }
    }

    pub fn read(&self, text: &str, name: &str) -> Option<Checksum> {
        let whole = matches!(self.sibling, Sibling::Suffix(_)).then(|| text.trim());
        if let Some(checksum) = whole.and_then(|digest| self.checksum(digest)) {
            return Some(checksum);
        }
        let mut digests = text
            .lines()
            .filter_map(entry)
            .filter(|entry| entry.name == name && entry.tag.is_none_or(|tag| tag == self.tag))
            .map(|entry| entry.digest.to_ascii_lowercase());
        let digest = digests.next()?;
        if digests.any(|other| other != digest) {
            return None;
        }
        self.checksum(&digest)
    }

    fn checksum(&self, digest: &str) -> Option<Checksum> {
        Checksum::whole_file(self.algorithm.clone(), digest, ChecksumOrigin::Sidecar).ok()
    }
}

pub fn file_name(url: &Url) -> Option<String> {
    let segment = url.path_segments()?.next_back()?;
    let decoded = percent_encoding::percent_decode_str(segment).decode_utf8().ok()?;
    Some(decoded.into_owned()).filter(|name| !name.is_empty())
}

struct Entry<'a> {
    tag: Option<&'a str>,
    digest: &'a str,
    name: &'a str,
}

fn entry(line: &str) -> Option<Entry<'_>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let tagged = line.rsplit_once(") = ").and_then(|(start, digest)| {
        let (tag, name) = start.split_once(" (")?;
        Some((Some(tag), digest.trim(), name))
    });
    let (tag, digest, name) = match tagged {
        Some(tagged) => tagged,
        None => {
            let (digest, name) = line.split_once(char::is_whitespace)?;
            (None, digest, name.trim_start().trim_start_matches('*'))
        }
    };
    let name = name.strip_prefix("./").unwrap_or(name);
    Some(Entry { tag, digest, name })
}
