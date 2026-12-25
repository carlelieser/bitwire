use unicode_normalization::UnicodeNormalization;

use crate::text::invisible;

const FALLBACK: &str = "download";
const MAX_PASSES: usize = 8;
pub const MAX_NAME_BYTES: usize = 255;
/// Windows device names (<https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file>),
/// plus the console's `CONIN$` and `CONOUT$`.
const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];
const MAX_ALIAS_HEAD: usize = 6;
/// Windows counts superscript one, two and three as digits after `COM` and `LPT`.
const DEVICE_DIGITS: [char; 13] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '\u{b9}', '\u{b2}', '\u{b3}',
];

/// Reruns until nothing changes, at most 8 times, so a cut never parts a joiner
/// from what it joins and the rule is idempotent.
pub fn sanitize(suggested: &str) -> String {
    settle(suggested).0
}

/// `None` where [`sanitize`] would fall back to `download`.
pub fn sanitize_named(suggested: &str) -> Option<String> {
    let is_nothing = cleaned(suggested).is_empty();
    (!is_nothing).then(|| sanitize(suggested))
}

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

fn pass(suggested: &str) -> String {
    let cut = cleaned(suggested);
    if cut.is_empty() { FALLBACK.to_owned() } else { cut }
}

fn cleaned(suggested: &str) -> String {
    let visible = invisible::keep(suggested);
    let last = visible.rsplit(['/', '\\']).next().unwrap_or_default();
    let composed: String = last.nfc().collect();
    let named = ordinary(&composed);
    truncate(trim_name(&named)).to_owned()
}

/// So it can never open a port or another file.
fn ordinary(name: &str) -> String {
    if is_device_name(name) {
        return format!("_{name}");
    }
    match short_name_tilde(name) {
        Some(tilde) => format!("{}_{}", &name[..tilde], &name[tilde + 1..]),
        None => name.to_owned(),
    }
}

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
