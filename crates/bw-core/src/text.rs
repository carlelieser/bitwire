//! The one rule for showing text that someone else chose, a plugin's or a
//! torrent's (PLUGINS §7.5, `texts` in api/plugin-ui-cases.json): the
//! characters of categories Cc, Cf, Zl and Zp are left out and the ends
//! trimmed, so a label, a log line, or a menu item cannot reorder, hide,
//! or break the text around it.

/// The code points left out besides the controls (Cc): every format
/// character (Cf) and the line and paragraph separators (Zl, Zp).
const UNSHOWN: &[(u32, u32)] = &[
    (0x00AD, 0x00AD),
    (0x0600, 0x0605),
    (0x061C, 0x061C),
    (0x06DD, 0x06DD),
    (0x070F, 0x070F),
    (0x0890, 0x0891),
    (0x08E2, 0x08E2),
    (0x180E, 0x180E),
    (0x200B, 0x200F),
    (0x2028, 0x202E),
    (0x2060, 0x2064),
    (0x2066, 0x206F),
    (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001),
    (0xE0020, 0xE007F),
];

const ELLIPSIS: char = '…';

/// Whether a client leaves `letter` out of text it did not write.
pub fn is_unshown(letter: char) -> bool {
    let code = u32::from(letter);
    letter.is_control()
        || UNSHOWN
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&code))
}

/// `raw` as every client shows it: unshown characters left out, then trimmed.
pub fn shown(raw: &str) -> String {
    let kept: String = raw.chars().filter(|letter| !is_unshown(*letter)).collect();
    kept.trim().to_owned()
}

/// [`shown`], then cut to `limit` characters, a cut ending in `…`.
pub fn shown_within(raw: &str, limit: usize) -> String {
    let text = shown(raw);
    if text.chars().nth(limit).is_none() {
        return text;
    }
    let mut kept: String = text.chars().take(limit.saturating_sub(1)).collect();
    kept.push(ELLIPSIS);
    kept
}
