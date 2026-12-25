pub mod invisible;
mod tables;

const ELLIPSIS: char = '…';

pub fn shown(raw: &str) -> String {
    invisible::keep(raw).trim().to_owned()
}

/// A cut that parts a joiner from what it joins leaves the joiner out too.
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
