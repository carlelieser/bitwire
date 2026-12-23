//! Text that came from someone else (a server, a torrent, a tracker, a peer,
//! a plugin) as every client shows it: without the characters the rule for
//! invisible characters removes, trimmed, and cut to a bound (ARCHITECTURE
//! §12.3; PLUGINS §7.5).

pub mod invisible;
mod tables;

const ELLIPSIS: char = '…';

/// `raw` as every client shows it: invisible characters left out
/// ([`invisible::keep`]), then trimmed.
pub fn shown(raw: &str) -> String {
    invisible::keep(raw).trim().to_owned()
}

/// [`shown`], then cut to `limit` characters, a cut ending in `…`. A cut
/// that parts a joiner from what it joins leaves the joiner out too.
pub fn shown_within(raw: &str, limit: usize) -> String {
    let text = shown(raw);
    if text.chars().nth(limit).is_none() {
        return text;
    }
    let head: String = text.chars().take(limit.saturating_sub(1)).collect();
    let mut kept = invisible::keep(&head);
    kept.push(ELLIPSIS);
    kept
}
