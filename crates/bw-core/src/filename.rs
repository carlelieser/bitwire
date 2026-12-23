//! Names a download may be written under (NFR-S5).

use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

const FALLBACK: &str = "download";
/// The longest file name, in bytes, that fits every supported file system.
pub const MAX_NAME_BYTES: usize = 255;
/// Names Windows opens as devices, with or without an extension: the list
/// in "Naming Files, Paths, and Namespaces"
/// (<https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file>);
/// `COM0` and `LPT0`, as the same page shows `COM0` as a device link; and
/// the console's `CONIN$` and `CONOUT$` (`CreateFile`, "Consoles").
const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];
/// The digits Windows reserves after `COM` and `LPT`: superscript one, two,
/// and three count as digits.
const DEVICE_DIGITS: [char; 13] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '\u{b9}', '\u{b2}', '\u{b3}',
];

/// A safe file name for `suggested`: its last path component, NFC-normalized,
/// without control or invisible formatting characters or trailing dots and
/// spaces, no Windows device name or 8.3 short name, at most 255 bytes;
/// never empty, `.`, or `..`. Applying it to its own output changes nothing.
pub fn sanitize(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let visible: String = last
        .chars()
        .filter(|&character| is_visible(character))
        .nfc()
        .collect();
    let named = ordinary(trim_name(&visible));
    let cut = trim_name(truncate(&named));
    if cut.is_empty() {
        FALLBACK.to_owned()
    } else {
        cut.to_owned()
    }
}

/// Bidirectional controls, zero-width characters, the word joiner, and the
/// byte order mark (category Cf) draw nothing, so a name could hide them.
fn is_visible(character: char) -> bool {
    !character.is_control() && get_general_category(character) != GeneralCategory::Format
}

/// `name`, made a plain file name where Windows would read it as a device
/// (`_` before it) or as the 8.3 short name of another file (`_` for its
/// `~`), so it can never open a port or another file.
fn ordinary(name: &str) -> String {
    if is_device_name(name) {
        return format!("_{name}");
    }
    match short_name_tilde(name) {
        Some(tilde) => format!("{}_{}", &name[..tilde], &name[tilde + 1..]),
        None => name.to_owned(),
    }
}

/// Where the `~` is in `name` when it has the form of a short name Windows
/// makes for a long one (`REPORT~1.PDF`): at most eight characters, then at
/// most three after a dot, with a `~` and digits ending the first part.
fn short_name_tilde(name: &str) -> Option<usize> {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let fits = name.is_ascii() && stem.len() <= 8 && extension.len() <= 3;
    let tilde = stem.rfind('~').filter(|&tilde| fits && tilde > 0)?;
    let digits = &stem[tilde + 1..];
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(tilde)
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
        let mut digits = stem.strip_prefix(prefix).unwrap_or_default().chars();
        let is_one_digit = digits.next().is_some_and(|digit| DEVICE_DIGITS.contains(&digit));
        is_one_digit && digits.next().is_none()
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
