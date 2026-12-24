//! The one rule for invisible characters (ARCHITECTURE §12.3): every
//! character of general category Cc, Cf, Zl, or Zp is removed, except where
//! it joins what is around it. Shown text and every file name Bitwire
//! chooses apply it, on the text as given, before any normalization.

use super::tables::{self, Joining};
pub use super::tables::{RuleTables, rule_tables};

const ZWNJ: char = '\u{200C}';
const ZWJ: char = '\u{200D}';
const BLACK_FLAG: char = '\u{1F3F4}';
/// VARIATION SELECTOR-16, which may follow the flag in a tag base.
const EMOJI_PRESENTATION: char = '\u{FE0F}';
const CANCEL_TAG: char = '\u{E007F}';
const TAGS: std::ops::RangeInclusive<char> = '\u{E0020}'..='\u{E007E}';
/// The most tags a subdivision id spells: three digits and four more.
const MAX_FLAG_TAGS: usize = 7;

/// `text` without the characters the rule removes.
pub fn keep(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    (0..characters.len())
        .filter(|&index| is_kept(&characters, index))
        .map(|index| characters[index])
        .collect()
}

/// Whether `character` is of a category the rule removes outside the
/// contexts where it joins: Cc, Cf, Zl, or Zp.
pub fn is_invisible(character: char) -> bool {
    tables::is_invisible(character)
}

/// Whether the character at `index` of `text` stays: it is not invisible,
/// or it is a joiner or a tag in a context that keeps it.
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

/// UTS #51 ED-14a on U+1F3F4 (with or without U+FE0F), its tags spelling a subdivision id and ended
/// by CANCEL TAG: whether the tag at `index` is one of that sequence.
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

/// Whether `text` ends in a tag base: U+1F3F4, alone or followed by U+FE0F.
fn is_tag_base(text: &[char]) -> bool {
    matches!(text, [.., BLACK_FLAG] | [.., BLACK_FLAG, EMOJI_PRESENTATION])
}

/// The ASCII character a tag character stands for.
fn untagged(tag: char) -> char {
    char::from_u32(u32::from(tag) - 0xE0000).unwrap_or_default()
}

/// Two lowercase letters or three digits, then one to four lowercase
/// letters or digits (`unicode_subdivision_id`, UTS #35).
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
