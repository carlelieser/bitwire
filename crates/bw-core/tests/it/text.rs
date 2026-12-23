//! The one rule for text from someone else: every control, format, line
//! separator, and paragraph separator character is left out, the ends are
//! trimmed, and a cut ends in `…`.

use bw_core::text::{is_unshown, shown, shown_within};

#[test]
fn every_control_format_and_separator_character_is_left_out() {
    let unshown = [
        '\u{0}',
        '\u{7}',
        '\u{1b}',
        '\u{7f}',
        '\u{85}',
        '\u{ad}',
        '\u{61c}',
        '\u{180e}',
        '\u{200b}',
        '\u{200d}',
        '\u{200e}',
        '\u{200f}',
        '\u{2028}',
        '\u{2029}',
        '\u{202a}',
        '\u{202e}',
        '\u{2060}',
        '\u{2066}',
        '\u{2069}',
        '\u{feff}',
        '\u{fff9}',
        '\u{110bd}',
        '\u{e0001}',
        '\u{e0041}',
        '\u{e007f}',
    ];
    for letter in unshown {
        assert!(is_unshown(letter), "U+{:04X} is shown", u32::from(letter));
        assert_eq!(shown(&format!("a{letter}b")), "ab", "U+{:04X}", u32::from(letter));
    }
    for letter in ['a', ' ', 'é', '\u{301}', '\u{200a}', '\u{fffd}', '中', '😀'] {
        assert!(!is_unshown(letter), "U+{:04X} is left out", u32::from(letter));
    }
}

#[test]
fn text_is_trimmed_and_cut_with_an_ellipsis() {
    assert_eq!(shown("  a\u{0}b\u{202e}c\u{2066}d e\u{301}  "), "abcd e\u{301}");
    assert_eq!(shown_within("abcdef", 6), "abcdef");
    assert_eq!(shown_within("abcdefg", 6), "abcde…");
    assert_eq!(shown_within("\u{200f}  abc  ", 3), "abc");
    let once = shown_within("  x \u{7}yyyy", 4);
    assert_eq!(once, "x y…");
    assert_eq!(
        shown_within(&once, 4),
        once,
        "the rule changes nothing it already applied"
    );
}
