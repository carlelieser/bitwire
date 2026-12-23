//! Tracker and web seed URLs from a torrent or a magnet link. They are
//! untrusted text: only `http`, `https`, and `udp` trackers and `http` and
//! `https` web seeds are kept, each at most `MAX_URL_BYTES` long, without
//! repeats, and at most `MAX_TRACKERS` and `MAX_WEB_SEEDS` of them.

use url::Url;

use super::bencode::{Dict, Value};
use super::limits::{MAX_TRACKERS, MAX_URL_BYTES, MAX_WEB_SEEDS};

const TRACKER_SCHEMES: [&str; 3] = ["http", "https", "udp"];
const WEB_SEED_SCHEMES: [&str; 2] = ["http", "https"];

/// The URL in `raw` when it is one of `schemes` and within bounds.
fn url_of(raw: &[u8], schemes: &[&str]) -> Option<String> {
    if raw.len() > MAX_URL_BYTES {
        return None;
    }
    let text = std::str::from_utf8(raw).ok()?.trim();
    let url = Url::parse(text).ok()?;
    let has_host = url.host_str().is_some_and(|host| !host.is_empty());
    (has_host && schemes.contains(&url.scheme())).then(|| url.to_string())
}

/// Tiers of trackers, the first tier tried first (BEP 12).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trackers {
    tiers: Vec<Vec<String>>,
    count: usize,
}

impl Trackers {
    pub fn tiers(&self) -> &[Vec<String>] {
        &self.tiers
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Adds `raw` to `tier` (the last one, or a new one when `tier` is past it).
    pub fn add(&mut self, tier: usize, raw: &[u8]) {
        let Some(url) = url_of(raw, &TRACKER_SCHEMES) else {
            return;
        };
        let is_known = self.tiers.iter().flatten().any(|known| *known == url);
        if is_known || self.count >= MAX_TRACKERS {
            return;
        }
        if tier >= self.tiers.len() {
            self.tiers.push(Vec::new());
        }
        let last = self.tiers.len() - 1;
        self.tiers[tier.min(last)].push(url);
        self.count += 1;
    }

    /// `announce-list` when the torrent has one, else `announce` (BEP 12).
    pub fn of_torrent(root: &Dict<'_>) -> Self {
        let mut trackers = Self::default();
        for tier in root.list("announce-list").unwrap_or_default() {
            let Value::List(urls) = tier else { continue };
            let index = trackers.tiers.len();
            for url in urls {
                if let Value::Bytes(raw) = url {
                    trackers.add(index, raw);
                }
            }
        }
        if let Some(raw) = root.bytes("announce").filter(|_| trackers.is_empty()) {
            trackers.add(0, raw);
        }
        trackers
    }
}

/// Web seeds (BEP 19): `url-list`, one URL or a list of them.
pub fn web_seeds_of_torrent(root: &Dict<'_>) -> Vec<String> {
    let raws: Vec<&[u8]> = match root.get("url-list") {
        Some(Value::Bytes(raw)) => vec![raw],
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::Bytes(raw) => Some(*raw),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut seeds = Vec::new();
    for raw in raws {
        add_web_seed(&mut seeds, raw);
    }
    seeds
}

/// Adds `raw` to `seeds` when it is a web seed URL not there yet.
pub fn add_web_seed(seeds: &mut Vec<String>, raw: &[u8]) {
    let Some(url) = url_of(raw, &WEB_SEED_SCHEMES) else {
        return;
    };
    if seeds.len() < MAX_WEB_SEEDS && !seeds.contains(&url) {
        seeds.push(url);
    }
}
