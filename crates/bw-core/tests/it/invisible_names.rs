//! The rule for invisible characters against an oracle written here from
//! the standards it cites, reading only Unicode properties: RFC 5892
//! Appendix A.1 and A.2, UAX #29 rule GB11, and UTS #51 ED-14a with a
//! subdivision id (UTS #35 `unicode_subdivision_id`).

use bw_core::filename::sanitize;
use bw_core::ports::AuthChallenge;
use bw_core::text::{self, invisible};
use icu_properties::props::{
    CanonicalCombiningClass, ExtendedPictographic, GeneralCategory, GraphemeClusterBreak, JoiningType,
};
use icu_properties::{CodePointMapData, CodePointSetData};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

fn is_removed_class(character: char) -> bool {
    let category = CodePointMapData::<GeneralCategory>::new().get(character);
    [
        GeneralCategory::Control,
        GeneralCategory::Format,
        GeneralCategory::LineSeparator,
        GeneralCategory::ParagraphSeparator,
    ]
    .contains(&category)
}

fn joining(character: char) -> JoiningType {
    CodePointMapData::<JoiningType>::new().get(character)
}

fn is_virama(character: Option<&char>) -> bool {
    character.is_some_and(|character| {
        CodePointMapData::<CanonicalCombiningClass>::new().get(*character) == CanonicalCombiningClass::Virama
    })
}

/// A.1: `(Joining_Type:{L,D})(Joining_Type:T)*\u200C(Joining_Type:T)*(Joining_Type:{R,D})`.
fn a1_pattern(text: &[char], at: usize) -> bool {
    let mut before = text[..at]
        .iter()
        .rev()
        .skip_while(|point| joining(**point) == JoiningType::Transparent);
    let mut after = text[at + 1..]
        .iter()
        .skip_while(|point| joining(**point) == JoiningType::Transparent);
    let left = before.next().map(|point| joining(*point));
    let right = after.next().map(|point| joining(*point));
    let is_left_joining = left == Some(JoiningType::LeftJoining) || left == Some(JoiningType::DualJoining);
    let is_right_joining =
        right == Some(JoiningType::RightJoining) || right == Some(JoiningType::DualJoining);
    is_left_joining && is_right_joining
}

/// GB11: `\p{Extended_Pictographic} Extend* ZWJ × \p{Extended_Pictographic}`.
fn gb11(text: &[char], at: usize) -> bool {
    let pictographic = CodePointSetData::new::<ExtendedPictographic>();
    let breaks = CodePointMapData::<GraphemeClusterBreak>::new();
    let mut before = text[..at]
        .iter()
        .rev()
        .skip_while(|point| breaks.get(**point) == GraphemeClusterBreak::Extend);
    let is_after_pictograph = before.next().is_some_and(|point| pictographic.contains(*point));
    is_after_pictograph
        && text
            .get(at + 1)
            .is_some_and(|point| pictographic.contains(*point))
}

/// The positions of the tags of every well-formed flag tag sequence in `text`.
fn flag_tag_positions(text: &[char]) -> Vec<usize> {
    let mut kept = Vec::new();
    for (base, character) in text.iter().enumerate() {
        if *character != '\u{1f3f4}' {
            continue;
        }
        let presented = text.get(base + 1) == Some(&'\u{fe0f}');
        let first = base + 1 + usize::from(presented);
        let spec: String = text[first..]
            .iter()
            .take_while(|point| ('\u{e0020}'..='\u{e007e}').contains(*point))
            .map(|point| char::from_u32(u32::from(*point) - 0xe0000).expect("ASCII"))
            .collect();
        let cancel = first + spec.len();
        if text.get(cancel) == Some(&'\u{e007f}') && is_subdivision_id(&spec) {
            kept.extend(first..=cancel);
        }
    }
    kept
}

/// `[a-z]{2}[a-z0-9]{1,4}` or `[0-9]{3}[a-z0-9]{1,4}`.
fn is_subdivision_id(spec: &str) -> bool {
    let is_alnum = |point: char| point.is_ascii_lowercase() || point.is_ascii_digit();
    let is_suffix = |rest: &str| (1..=4).contains(&rest.len()) && rest.chars().all(is_alnum);
    let has_two_letters = spec.len() >= 2 && spec[..2].chars().all(|point| point.is_ascii_lowercase());
    let has_three_digits = spec.len() >= 3 && spec[..3].chars().all(|point| point.is_ascii_digit());
    let is_letter_region = has_two_letters && is_suffix(&spec[2..]);
    let is_digit_region = has_three_digits && is_suffix(&spec[3..]);
    is_letter_region || is_digit_region
}

/// Whether the standards keep the character at `at`.
fn oracle_keeps(text: &[char], at: usize) -> bool {
    let character = text[at];
    if !is_removed_class(character) {
        return true;
    }
    let is_after_virama = at > 0 && is_virama(text.get(at - 1));
    match character {
        '\u{200c}' => is_after_virama || a1_pattern(text, at),
        '\u{200d}' => is_after_virama || gb11(text, at),
        _ => flag_tag_positions(text).contains(&at),
    }
}

/// Letters that join and that do not, viramas, marks, joiners, emoji,
/// flags, invisible characters, separators, and dots.
const PIECES: [&str; 39] = [
    "a",
    "b",
    ".",
    " ",
    "/",
    "\\",
    "\u{915}",
    "\u{937}",
    "\u{94d}",
    "\u{93c}",
    "\u{628}",
    "\u{627}",
    "\u{6cc}",
    "\u{64b}",
    "\u{a872}",
    "\u{200c}",
    "\u{200d}",
    "\u{1f469}",
    "\u{1f4bb}",
    "\u{2764}",
    "\u{1f525}",
    "\u{fe0f}",
    "\u{1f3fd}",
    "\u{1f3f4}",
    "\u{e007f}",
    "\u{202e}",
    "\u{feff}",
    "\u{200b}",
    "\u{2028}",
    "\u{2029}",
    "\u{1}",
    "\t",
    "\u{85}",
    "\u{ad}",
    "\u{e0001}",
    "e\u{301}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{1f3f4}\u{e0031}\u{e0032}\u{e0033}\u{e0061}\u{e007f}",
    "\u{1f3f4}\u{fe0f}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
];

fn piece() -> impl Strategy<Value = String> {
    let tags = "[a-zA-Z0-9 .]{0,9}".prop_map(|ascii| {
        ascii
            .chars()
            .map(|point| char::from_u32(u32::from(point) + 0xe0000).expect("a tag"))
            .collect::<String>()
    });
    let pieces = prop::sample::select(PIECES.to_vec()).prop_map(str::to_owned);
    prop_oneof![4 => pieces, 1 => tags, 1 => "\\PC{0,3}"]
}

fn tricky() -> impl Strategy<Value = String> {
    prop::collection::vec(piece(), 0..90).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 768,
        rng_seed: RngSeed::Fixed(0x005e_eda2),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn keep_removes_exactly_what_the_standards_remove(text in tricky()) {
        let characters: Vec<char> = text.chars().collect();
        let expected: String = (0..characters.len())
            .filter(|&at| oracle_keeps(&characters, at))
            .map(|at| characters[at])
            .collect();
        prop_assert_eq!(invisible::keep(&text), expected);
    }

    #[test]
    fn a_sanitized_name_holds_only_what_the_standards_keep(text in tricky()) {
        let cleaned = sanitize(&text);
        let characters: Vec<char> = cleaned.chars().collect();
        for at in 0..characters.len() {
            prop_assert!(oracle_keeps(&characters, at), "{:?} at {} of {:?}", characters[at], at, cleaned);
        }
        prop_assert_eq!(sanitize(&cleaned), cleaned.clone());
    }

    #[test]
    fn applying_the_rule_again_changes_nothing(raw in tricky()) {
        let name = sanitize(&raw);
        prop_assert_eq!(sanitize(&name), name.clone());
        let shown = text::shown(&raw);
        prop_assert_eq!(text::shown(&shown), shown.clone());
        let cut = text::shown_within(&raw, 9);
        prop_assert_eq!(text::shown_within(&cut, 9), cut.clone());
        let realm = AuthChallenge::shown_realm(&raw.repeat(4));
        prop_assert_eq!(realm.as_deref().and_then(AuthChallenge::shown_realm), realm.clone());
    }
}
