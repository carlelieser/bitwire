//! Names a download may be written under (NFR-S5).

use unicode_normalization::UnicodeNormalization;

use crate::text::invisible;

const FALLBACK: &str = "download";
/// The longest file name, in bytes, that fits every supported file system.
pub const MAX_NAME_BYTES: usize = 255;
const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

/// A safe file name for `suggested`: without the characters the rule for
/// invisible characters removes ([`invisible::keep`], on the name as given),
/// its last path component, NFC-normalized, no Windows device name, without
/// trailing dots and spaces, at most 255 bytes; never empty, `.`, or `..`.
/// The rule runs again on its result until nothing changes, so a cut never
/// leaves a joiner parted from what it joins, and applying it to its own
/// output changes nothing (ARCHITECTURE §12.3).
pub fn sanitize(suggested: &str) -> String {
    let mut name = pass(suggested);
    loop {
        let again = pass(&name);
        if again == name {
            return name;
        }
        name = again;
    }
}

/// The rule once, in the order ARCHITECTURE §12.3 gives.
fn pass(suggested: &str) -> String {
    let visible = invisible::keep(suggested);
    let last = visible.rsplit(['/', '\\']).next().unwrap_or_default();
    let composed: String = last.nfc().collect();
    let named = if is_device_name(&composed) {
        format!("_{composed}")
    } else {
        composed
    };
    let cut = truncate(trim_name(&named));
    if cut.is_empty() {
        FALLBACK.to_owned()
    } else {
        cut.to_owned()
    }
}

fn trim_name(name: &str) -> &str {
    name.trim_start()
        .trim_end_matches(|character: char| character == '.' || character.is_whitespace())
}

/// Windows treats `CON` and `CON.txt` alike, and ignores spaces before the dot.
fn is_device_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    DEVICES.contains(&stem.as_str()) || is_numbered_device(&stem)
}

fn is_numbered_device(stem: &str) -> bool {
    NUMBERED_DEVICES.iter().any(|prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|digit| matches!(digit.as_bytes(), [b'1'..=b'9']))
    })
}

fn truncate(name: &str) -> &str {
    cut_to(name, MAX_NAME_BYTES)
}

/// The longest prefix of `text` within `limit` bytes that ends on a character.
pub(crate) fn cut_to(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
