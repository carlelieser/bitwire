//! Checksums published next to a download (FEATURES F-4.1): where they are
//! looked for, and the files that hold them.

use url::Url;

use crate::checksum::{Algorithm, Checksum, ChecksumOrigin};

/// Where one kind of sidecar file is, next to the download's URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sibling {
    /// The URL's path with this appended, as `{url}.sha256`.
    Suffix(&'static str),
    /// A file of this name in the URL's folder, listing several files.
    InFolder(&'static str),
}

/// One kind of sidecar file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sidecar {
    pub sibling: Sibling,
    pub algorithm: Algorithm,
    /// A longer file is not read.
    pub max_bytes: u64,
}

/// The sidecar files looked for, in order; the first that names the file wins.
pub const SIDECARS: [Sidecar; 2] = [
    Sidecar {
        sibling: Sibling::Suffix(".sha256"),
        algorithm: Algorithm::Sha256,
        max_bytes: 64 * 1024,
    },
    Sidecar {
        sibling: Sibling::InFolder("SHA256SUMS"),
        algorithm: Algorithm::Sha256,
        max_bytes: 1024 * 1024,
    },
];

/// A checksum found in a sidecar file, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Published {
    pub checksum: Checksum,
    pub url: Url,
}

impl Sidecar {
    /// The sidecar's URL for the download at `url`, without its query or
    /// fragment; `None` for a URL without a file name.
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

    /// The checksum `text` gives the file `name`. A `{url}.sha256` file
    /// may hold the bare digest, or a single entry for a file of any name;
    /// a list holds entries, and only the one for `name` counts.
    pub fn read(&self, text: &str, name: &str) -> Option<Checksum> {
        let whole = matches!(self.sibling, Sibling::Suffix(_)).then(|| text.trim());
        if let Some(checksum) = whole.and_then(|digest| self.checksum(digest)) {
            return Some(checksum);
        }
        let entries: Vec<(&str, &str)> = text.lines().filter_map(entry).collect();
        let named = entries.iter().find(|(_, listed)| *listed == name);
        let only = match (self.sibling, entries.as_slice()) {
            (Sibling::Suffix(_), [single]) => Some(single),
            _ => None,
        };
        let (digest, _) = named.or(only)?;
        self.checksum(digest)
    }

    fn checksum(&self, digest: &str) -> Option<Checksum> {
        Checksum::whole_file(self.algorithm.clone(), digest, ChecksumOrigin::Sidecar).ok()
    }
}

/// The URL's last path segment, percent-decoded, as a checksum file lists it.
pub fn file_name(url: &Url) -> Option<String> {
    let segment = url.path_segments()?.next_back()?;
    let decoded = percent_encoding::percent_decode_str(segment).decode_utf8().ok()?;
    Some(decoded.into_owned()).filter(|name| !name.is_empty())
}

/// One line as `sha256sum` writes it (`<hex>  <name>`, `<hex> *<name>` in
/// binary mode) or as BSD's `sha256` does (`SHA256 (<name>) = <hex>`):
/// the digest and the file name, without a leading `./`.
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let tagged = line
        .rsplit_once(") = ")
        .and_then(|(start, digest)| Some((digest.trim(), start.split_once(" (")?.1)));
    let (digest, name) = match tagged {
        Some(tagged) => tagged,
        None => {
            let (digest, name) = line.split_once(char::is_whitespace)?;
            (digest, name.trim_start().trim_start_matches('*'))
        }
    };
    Some((digest, name.strip_prefix("./").unwrap_or(name)))
}
