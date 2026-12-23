//! Names a download may be written under (NFR-S5).

use unicode_normalization::UnicodeNormalization;

use crate::text::invisible;

const FALLBACK: &str = "download";
/// The most passes of the rule [`sanitize`] runs (ARCHITECTURE §12.3).
const MAX_PASSES: usize = 8;
/// The longest file name, in bytes, that fits every supported file system.
pub const MAX_NAME_BYTES: usize = 255;
const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

/// A safe file name for `suggested`: without the characters the rule for
/// invisible characters removes ([`invisible::keep`], on the name as given),
/// its last path component, NFC-normalized, no Windows device name, without
/// trailing dots and spaces, at most 255 bytes; never empty, `.`, or `..`.
/// The rule runs again on its result until nothing changes, at most 8 times,
/// past which the name is `download`, so a cut never leaves a joiner parted
/// from what it joins, and applying it to its own output changes nothing
/// (ARCHITECTURE §12.3).
pub fn sanitize(suggested: &str) -> String {
    settle(suggested).0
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
        "sanitize: {suggested:?} still changes after {MAX_PASSES} passes"
    );
    if is_settled {
        (name, passes)
    } else {
        (FALLBACK.to_owned(), passes)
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
