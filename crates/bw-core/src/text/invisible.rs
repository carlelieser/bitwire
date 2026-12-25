//! Applied on the text as given, before any normalization.

use super::tables::{self, Joining};
pub use super::tables::{RuleTables, rule_tables};

const ZWNJ: char = '\u{200C}';
const ZWJ: char = '\u{200D}';
const BLACK_FLAG: char = '\u{1F3F4}';
const EMOJI_PRESENTATION: char = '\u{FE0F}';
const CANCEL_TAG: char = '\u{E007F}';
const TAGS: std::ops::RangeInclusive<char> = '\u{E0020}'..='\u{E007E}';
const MAX_FLAG_TAGS: usize = 7;

pub fn keep(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    (0..characters.len())
        .filter(|&index| is_kept(&characters, index))
        .map(|index| characters[index])
        .collect()
}

pub fn is_invisible(character: char) -> bool {
    tables::is_invisible(character)
}

pub fn is_kept(text: &[char], index: usize) -> bool {
    let character = text[index];
    if !is_invisible(character) {
        return true;
    }
    match character {
        ZWNJ => follows_virama(text, index) || joins_letters(text, index),
        ZWJ => follows_virama(text, index) || joins_pictographs(text, index),
        _ if is_tag(character) => is_flag_tag(text, index),
        _ => false,
    }
}

/// RFC 5892 A.1 and A.2: the character before has Canonical_Combining_Class 9.
fn follows_virama(text: &[char], index: usize) -> bool {
    index > 0 && tables::is_virama(text[index - 1])
}

/// RFC 5892 A.1: `(L|D) T* ZWNJ T* (R|D)` by Joining_Type.
fn joins_letters(text: &[char], index: usize) -> bool {
    let is_transparent = |character: &&char| tables::joining(**character) == Joining::Transparent;
    let before = text[..index]
        .iter()
        .rev()
        .find(|character| !is_transparent(character));
    let after = text[index + 1..]
        .iter()
        .find(|character| !is_transparent(character));
    let can_join_next =
        |character: &char| matches!(tables::joining(*character), Joining::Left | Joining::Dual);
    let can_join_previous =
        |character: &char| matches!(tables::joining(*character), Joining::Right | Joining::Dual);
    before.is_some_and(can_join_next) && after.is_some_and(can_join_previous)
}

/// UAX #29 GB11: `\p{Extended_Pictographic} Extend* ZWJ × \p{Extended_Pictographic}`.
fn joins_pictographs(text: &[char], index: usize) -> bool {
    let before = text[..index]
        .iter()
        .rev()
        .find(|character| !tables::is_extend(**character));
    let after = text.get(index + 1);
    before.is_some_and(|character| tables::is_pictographic(*character))
        && after.is_some_and(|character| tables::is_pictographic(*character))
}

fn is_tag(character: char) -> bool {
    TAGS.contains(&character) || character == CANCEL_TAG
}

fn is_flag_tag(text: &[char], index: usize) -> bool {
    let before = text[..index]
        .iter()
        .rev()
        .take(MAX_FLAG_TAGS + 1)
        .take_while(|character| TAGS.contains(*character))
        .count();
    let start = index - before;
    if !is_tag_base(&text[..start]) {
        return false;
    }
    let spec: String = text[start..]
        .iter()
        .take(MAX_FLAG_TAGS + 1)
        .take_while(|character| TAGS.contains(*character))
        .map(|&character| untagged(character))
        .collect();
    let end = start + spec.len();
    text.get(end) == Some(&CANCEL_TAG) && index <= end && is_subdivision_id(&spec)
}

fn is_tag_base(text: &[char]) -> bool {
    matches!(text, [.., BLACK_FLAG] | [.., BLACK_FLAG, EMOJI_PRESENTATION])
}

fn untagged(tag: char) -> char {
    char::from_u32(u32::from(tag) - 0xE0000).unwrap_or_default()
}

/// `unicode_subdivision_id` of UTS #35.
fn is_subdivision_id(spec: &str) -> bool {
    let region = if spec.bytes().take(2).all(|byte| byte.is_ascii_lowercase()) {
        2
    } else if spec.bytes().take(3).all(|byte| byte.is_ascii_digit()) {
        3
    } else {
        return false;
    };
    let suffix = spec.get(region..).unwrap_or_default();
    let is_suffix_char = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    (1..=4).contains(&suffix.len()) && suffix.bytes().all(is_suffix_char)
}
