//! Text that came from someone else (a torrent, a tracker, a peer) made
//! safe to show: the one place such text is cleaned before a client sees
//! it (FEATURES F-2.10, "Untrusted metadata").

use unicode_normalization::UnicodeNormalization;

use crate::filename::is_visible;

/// `raw` without control or bidi-override characters, NFC-normalized,
/// trimmed, and at most `max_chars` characters. Applying it to its own
/// output with the same bound changes nothing.
pub fn untrusted(raw: &str, max_chars: usize) -> String {
    let visible: String = raw
        .chars()
        .filter(|&character| is_visible(character))
        .nfc()
        .collect();
    let cut: String = visible.trim().chars().take(max_chars).collect();
    cut.trim_end().to_owned()
}
