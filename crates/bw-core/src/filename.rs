//! Names a download may be written under (NFR-S5).

use unicode_normalization::UnicodeNormalization;

use crate::text::invisible;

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
/// The most characters Windows keeps before the `~` of a short name.
const MAX_ALIAS_HEAD: usize = 6;
/// The digits Windows reserves after `COM` and `LPT`: superscript one, two,
/// and three count as digits.
const DEVICE_DIGITS: [char; 13] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '\u{b9}', '\u{b2}', '\u{b3}',
];

/// A safe file name for `suggested`: without the characters the rule for
/// invisible characters removes ([`invisible::keep`], on the name as given),
/// its last path component, NFC-normalized, no Windows device name or 8.3
/// short-name form, without trailing dots and spaces, at most 255 bytes;
/// never empty, `.`, or `..`. The rule runs again on its result until
/// nothing changes, so a cut never leaves a joiner parted from what it
/// joins, and applying it to its own output changes nothing (ARCHITECTURE
/// §12.3).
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
    let named = ordinary(&composed);
    let cut = truncate(trim_name(&named));
    if cut.is_empty() {
        FALLBACK.to_owned()
    } else {
        cut.to_owned()
    }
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
/// makes for a long one (`REPORT~1.PDF`, `RÉSUM~1.TXT`): one to six
/// characters of any script, `~`, and digits, then an extension of at most
/// three characters after the last dot.
fn short_name_tilde(name: &str) -> Option<usize> {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let tilde = stem.rfind('~').filter(|_| extension.chars().count() <= 3)?;
    let is_alias_head = (1..=MAX_ALIAS_HEAD).contains(&stem[..tilde].chars().count());
    let digits = &stem[tilde + 1..];
    let is_numbered = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    (is_alias_head && is_numbered).then_some(tilde)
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
