//! What counts as a copied link (FEATURES F-1.2): text that is only links to
//! files of the extensions the user listed.

use std::collections::HashSet;

use percent_encoding::percent_decode_str;
use serde::Serialize;
use url::Url;

use super::guard::MAX_BYTES;

/// A link the monitor may offer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CopiedLink {
    /// The address as copied.
    pub url: String,
    pub filename: String,
    /// The host, with the port when it is not the scheme's own.
    pub host: String,
}

/// The schemes of the downloads the engine makes.
const SCHEMES: [&str; 2] = ["http", "https"];
/// More lines are not a few links.
const MAX_LINKS: usize = 100;

/// The links in `text`, one per line, each once. The clipboard counts only
/// when every line is such a link; any other text is left alone.
pub fn copied_links(text: &str, extensions: &[String]) -> Vec<CopiedLink> {
    if text.len() > MAX_BYTES {
        return Vec::new();
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() || lines.len() > MAX_LINKS {
        return Vec::new();
    }
    let wanted: HashSet<String> = extensions
        .iter()
        .map(|extension| extension.to_lowercase())
        .collect();
    let links: Option<Vec<CopiedLink>> = lines.iter().map(|line| link_of(line, &wanted)).collect();
    let mut seen = HashSet::new();
    let mut links = links.unwrap_or_default();
    links.retain(|link| seen.insert(link.url.clone()));
    links
}

fn link_of(line: &str, extensions: &HashSet<String>) -> Option<CopiedLink> {
    let url = Url::parse(line).ok()?;
    if !SCHEMES.contains(&url.scheme()) {
        return None;
    }
    let host = url.host_str().filter(|host| !host.is_empty())?;
    let host = url
        .port()
        .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
    let filename = filename_of(&url);
    extensions.contains(&extension_of(&filename)).then(|| CopiedLink {
        url: line.to_owned(),
        filename,
        host,
    })
}

/// The last segment of the path, unescaped; as it is when its escapes are broken.
fn filename_of(url: &Url) -> String {
    let segment = url
        .path_segments()
        .and_then(|mut segments| segments.rfind(|segment| !segment.is_empty()))
        .unwrap_or_default();
    percent_decode_str(segment)
        .decode_utf8()
        .map_or_else(|_| segment.to_owned(), |decoded| decoded.into_owned())
}

fn extension_of(filename: &str) -> String {
    filename
        .rsplit_once('.')
        .map_or_else(String::new, |(_, extension)| extension.to_lowercase())
}
