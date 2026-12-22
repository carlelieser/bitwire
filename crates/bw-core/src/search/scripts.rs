//! The Unicode data search words depend on beyond normalization and case.

use std::ops::RangeInclusive;

/// Combining marks search ignores: the generic diacritics of every script,
/// and the optional vowel and cantillation marks of Hebrew and Arabic.
/// Marks a script spells words with, such as Devanagari's vowel signs or
/// Japanese's voicing marks, are kept.
const ACCENTS: [RangeInclusive<char>; 8] = [
    '\u{0300}'..='\u{036F}',
    '\u{1AB0}'..='\u{1AFF}',
    '\u{1DC0}'..='\u{1DFF}',
    '\u{20D0}'..='\u{20FF}',
    '\u{FE20}'..='\u{FE2F}',
    '\u{0591}'..='\u{05C7}',
    '\u{064B}'..='\u{065F}',
    '\u{0670}'..='\u{0670}',
];

/// Lower-case letters that fold to other letters: dotless i and final
/// sigma to their usual forms, sharp s as full case folding spells it,
/// and Latin letters whose stroke no decomposition removes.
const LETTER_FOLDS: [(char, &str); 8] = [
    ('ı', "i"),
    ('ς', "σ"),
    ('ß', "ss"),
    ('ł', "l"),
    ('ø', "o"),
    ('đ', "d"),
    ('ħ', "h"),
    ('ŧ', "t"),
];

/// Scripts written without spaces between words: Han, Hiragana,
/// Katakana, Thai, Lao, Khmer, and Myanmar.
const UNSPACED: [RangeInclusive<char>; 14] = [
    '\u{0E00}'..='\u{0EFF}',
    '\u{1000}'..='\u{109F}',
    '\u{1780}'..='\u{17FF}',
    '\u{2E80}'..='\u{2FDF}',
    '\u{3005}'..='\u{3007}',
    '\u{3021}'..='\u{3029}',
    '\u{3038}'..='\u{303C}',
    '\u{3040}'..='\u{30FF}',
    '\u{31F0}'..='\u{31FF}',
    '\u{3400}'..='\u{4DBF}',
    '\u{4E00}'..='\u{9FFF}',
    '\u{F900}'..='\u{FAFF}',
    '\u{AA60}'..='\u{AA7F}',
    '\u{20000}'..='\u{3FFFF}',
];

fn is_in(ranges: &[RangeInclusive<char>], character: char) -> bool {
    ranges.iter().any(|range| range.contains(&character))
}

pub fn is_accent(character: char) -> bool {
    is_in(&ACCENTS, character)
}

pub fn is_unspaced(character: char) -> bool {
    is_in(&UNSPACED, character)
}

pub fn letter_fold(character: char) -> Option<&'static str> {
    LETTER_FOLDS
        .iter()
        .find(|(from, _)| *from == character)
        .map(|(_, to)| *to)
}
