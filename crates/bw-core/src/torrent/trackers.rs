//! A URL with a user name or password is left out, as no sign-in goes with it. `Debug` shows
//! origins only, as a private tracker's path holds a passkey.

use std::fmt;

use url::Url;

use super::bencode::{Dict, Value};
use super::limits::{MAX_TRACKERS, MAX_URL_BYTES, MAX_WEB_SEEDS};

const TRACKER_SCHEMES: [&str; 3] = ["http", "https", "udp"];
const WEB_SEED_SCHEMES: [&str; 2] = ["http", "https"];

fn url_of(raw: &[u8], schemes: &[&str]) -> Option<String> {
    if raw.len() > MAX_URL_BYTES {
        return None;
    }
    let text = std::str::from_utf8(raw).ok()?.trim();
    let url = Url::parse(text).ok()?;
    let has_host = url.host_str().is_some_and(|host| !host.is_empty());
    let has_login = !url.username().is_empty() || url.password().is_some();
    let is_kept = has_host && !has_login && schemes.contains(&url.scheme());
    is_kept.then(|| url.to_string())
}

fn origin_of(url: &str) -> String {
    let Ok(url) = Url::parse(url) else {
        return String::new();
    };
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}

/// URLs shown by their origins only, as a path or query can hold a key.
pub(crate) struct Origins<'a>(pub(crate) &'a [String]);

impl fmt::Debug for Origins<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_list()
            .entries(self.0.iter().map(|url| origin_of(url)))
            .finish()
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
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

    pub fn add(&mut self, tier: usize, raw: &[u8]) {
        if self.count >= MAX_TRACKERS {
            return;
        }
        let Some(url) = url_of(raw, &TRACKER_SCHEMES) else {
            return;
        };
        if self.tiers.iter().flatten().any(|known| *known == url) {
            return;
        }
        if tier >= self.tiers.len() {
            self.tiers.push(Vec::new());
        }
        let last = self.tiers.len() - 1;
        self.tiers[tier.min(last)].push(url);
        self.count += 1;
    }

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

impl fmt::Debug for Trackers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tiers: Vec<Origins<'_>> = self.tiers.iter().map(|tier| Origins(tier)).collect();
        formatter.debug_tuple("Trackers").field(&tiers).finish()
    }
}

/// A swarm is never given either: the engine announces itself.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Sources {
    pub trackers: Trackers,
    pub web_seeds: Vec<String>,
}

impl Sources {
    pub(crate) fn of_torrent(root: &Dict<'_>) -> Self {
        Self {
            trackers: Trackers::of_torrent(root),
            web_seeds: web_seeds_of_torrent(root),
        }
    }
}

impl fmt::Debug for Sources {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Sources")
            .field("trackers", &self.trackers)
            .field("web_seeds", &Origins(&self.web_seeds))
            .finish()
    }
}

fn web_seeds_of_torrent(root: &Dict<'_>) -> Vec<String> {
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

pub fn add_web_seed(seeds: &mut Vec<String>, raw: &[u8]) {
    if seeds.len() >= MAX_WEB_SEEDS {
        return;
    }
    let Some(url) = url_of(raw, &WEB_SEED_SCHEMES) else {
        return;
    };
    if !seeds.contains(&url) {
        seeds.push(url);
    }
}
