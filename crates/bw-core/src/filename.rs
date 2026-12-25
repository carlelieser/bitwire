//! Names a download may be written under (NFR-S5).

use unicode_normalization::UnicodeNormalization;

use crate::text::invisible;

const FALLBACK: &str = "download";
/// The most passes of the rule [`sanitize`] runs (ARCHITECTURE §12.3).
const MAX_PASSES: usize = 8;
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
/// nothing changes, at most 8 times, past which the name is `download`, so a
/// cut never leaves a joiner parted from what it joins, and applying it to
/// its own output changes nothing (ARCHITECTURE §12.3).
pub fn sanitize(suggested: &str) -> String {
    settle(suggested).0
}

/// [`sanitize`]'s name for `suggested`, or `None` where the rule leaves
/// nothing of it and [`sanitize`] falls back to `download`: a name of only
/// dots, spaces, or invisible characters names nothing.
pub fn sanitize_named(suggested: &str) -> Option<String> {
    let is_nothing = cleaned(suggested).is_empty();
    (!is_nothing).then(|| sanitize(suggested))
}

/// The rule run until nothing changes, and how many passes that took.
fn settle(suggested: &str) -> (String, usize) {
    let mut name = suggested.to_owned();
    let mut passes = 0;
    let mut is_settled = false;
    while !is_settled && passes < MAX_PASSES {
        let again = pass(&name);
        is_settled = again == name;
        name = again;
        passes += 1;
    }
    debug_assert!(
        is_settled,
        "sanitize: a name of {} bytes still changes after {MAX_PASSES} passes",
        suggested.len()
    );
    if is_settled {
        (name, passes)
    } else {
        (FALLBACK.to_owned(), passes)
    }
}

/// The rule once, in the order ARCHITECTURE §12.3 gives.
fn pass(suggested: &str) -> String {
    let cut = cleaned(suggested);
    if cut.is_empty() { FALLBACK.to_owned() } else { cut }
}

/// One pass of the rule without its fallback: empty when nothing is left.
fn cleaned(suggested: &str) -> String {
    let visible = invisible::keep(suggested);
    let last = visible.rsplit(['/', '\\']).next().unwrap_or_default();
    let composed: String = last.nfc().collect();
    let named = ordinary(&composed);
    truncate(trim_name(&named)).to_owned()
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed, TestRunner};

    use super::*;

    /// Pieces that make a pass change what the one before left: joiners and
    /// what they join, marks NFC reorders, device names, dots, spaces, and
    /// runs long enough to reach the 255-byte cut.
    const PIECES: [&str; 20] = [
        "a",
        "\u{e9}",
        "e\u{301}",
        ".",
        " ",
        "/",
        "CON",
        "\u{200b}",
        "\u{200c}",
        "\u{200d}",
        "\u{1f469}",
        "\u{915}",
        "\u{94d}",
        "\u{93c}",
        "\u{628}",
        "\u{fe0f}",
        "\u{1f3f4}",
        "\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
        "\u{1f469}\u{200d}\u{1f4bb}",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ];

    #[test]
    fn one_pass_removes_invisible_characters_before_it_tests_device_names() {
        assert_eq!(pass("CO\u{200B}N"), "_CON");
    }

    #[test]
    fn no_name_needs_the_most_passes() {
        let config = Config {
            cases: 2048,
            rng_seed: RngSeed::Fixed(0x00ca_9a55),
            failure_persistence: None,
            ..Config::default()
        };
        let names = prop::collection::vec(prop::sample::select(PIECES.to_vec()), 0..120)
            .prop_map(|pieces| pieces.concat());
        let most = Cell::new(0);
        TestRunner::new(config)
            .run(&names, |name| {
                let (_, passes) = settle(&name);
                most.set(most.get().max(passes));
                prop_assert!(passes < MAX_PASSES, "{name:?} took {passes} passes");
                Ok(())
            })
            .expect("every name settles before the most passes");
        eprintln!("the most passes any name took: {}", most.get());
    }
}
