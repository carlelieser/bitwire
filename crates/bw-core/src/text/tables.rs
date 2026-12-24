//! The Unicode properties the rule for invisible characters reads, from
//! `icu_properties` (ARCHITECTURE §13).

use std::ops::RangeInclusive;

use icu_properties::props::{
    CanonicalCombiningClass, ExtendedPictographic, GeneralCategory, GeneralCategoryGroup,
    GraphemeClusterBreak, JoiningType,
};
use icu_properties::{CodePointMapData, CodePointSetData};
use serde::Serialize;

/// How a letter joins its neighbours, in the classes RFC 5892 Appendix A.1
/// reads (`Joining_Type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Joining {
    /// Joins on both sides (`D`).
    Dual,
    /// Joins to the letter after it (`L`).
    Left,
    /// Joins to the letter before it (`R`).
    Right,
    /// Lets the letters around it join through it (`T`).
    Transparent,
    /// Any other.
    Other,
}

/// General categories Cc, Cf, Zl, and Zp.
const INVISIBLE: GeneralCategoryGroup = GeneralCategoryGroup::Control
    .union(GeneralCategoryGroup::Format)
    .union(GeneralCategoryGroup::LineSeparator)
    .union(GeneralCategoryGroup::ParagraphSeparator);

/// Whether `character` is of general category Cc, Cf, Zl, or Zp.
pub(crate) fn is_invisible(character: char) -> bool {
    INVISIBLE.contains(CodePointMapData::<GeneralCategory>::new().get(character))
}

/// Whether `character` has `Canonical_Combining_Class` 9 (Virama).
pub(crate) fn is_virama(character: char) -> bool {
    CodePointMapData::<CanonicalCombiningClass>::new().get(character) == CanonicalCombiningClass::Virama
}

pub(crate) fn joining(character: char) -> Joining {
    match CodePointMapData::<JoiningType>::new().get(character) {
        JoiningType::DualJoining => Joining::Dual,
        JoiningType::LeftJoining => Joining::Left,
        JoiningType::RightJoining => Joining::Right,
        JoiningType::Transparent => Joining::Transparent,
        _ => Joining::Other,
    }
}

pub(crate) fn is_pictographic(character: char) -> bool {
    CodePointSetData::new::<ExtendedPictographic>().contains(character)
}

/// Whether `character` has `Grapheme_Cluster_Break=Extend`.
pub(crate) fn is_extend(character: char) -> bool {
    CodePointMapData::<GraphemeClusterBreak>::new().get(character) == GraphemeClusterBreak::Extend
}

/// The tables a client without these properties needs to apply the same
/// rule, as code point ranges, first and last included
/// (`api/text-rule.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTables {
    /// General categories Cc, Cf, Zl, and Zp.
    pub invisible: Vec<[u32; 2]>,
    /// `Canonical_Combining_Class` 9.
    pub virama: Vec<[u32; 2]>,
    /// `Joining_Type` D.
    pub dual_joining: Vec<[u32; 2]>,
    /// `Joining_Type` L.
    pub left_joining: Vec<[u32; 2]>,
    /// `Joining_Type` R.
    pub right_joining: Vec<[u32; 2]>,
    /// `Joining_Type` T.
    pub transparent: Vec<[u32; 2]>,
    /// `Extended_Pictographic`.
    pub extended_pictographic: Vec<[u32; 2]>,
    /// `Grapheme_Cluster_Break=Extend`.
    pub extend: Vec<[u32; 2]>,
}

/// The tables the rule reads, for clients.
pub fn rule_tables() -> RuleTables {
    let joining = CodePointMapData::<JoiningType>::new();
    let of_joining = |value| listed(joining.iter_ranges_for_value(value));
    RuleTables {
        invisible: listed(CodePointMapData::<GeneralCategory>::new().iter_ranges_for_group(INVISIBLE)),
        virama: listed(
            CodePointMapData::<CanonicalCombiningClass>::new()
                .iter_ranges_for_value(CanonicalCombiningClass::Virama),
        ),
        dual_joining: of_joining(JoiningType::DualJoining),
        left_joining: of_joining(JoiningType::LeftJoining),
        right_joining: of_joining(JoiningType::RightJoining),
        transparent: of_joining(JoiningType::Transparent),
        extended_pictographic: listed(CodePointSetData::new::<ExtendedPictographic>().iter_ranges()),
        extend: listed(
            CodePointMapData::<GraphemeClusterBreak>::new()
                .iter_ranges_for_value(GraphemeClusterBreak::Extend),
        ),
    }
}

fn listed(ranges: impl Iterator<Item = RangeInclusive<u32>>) -> Vec<[u32; 2]> {
    ranges.map(|range| [*range.start(), *range.end()]).collect()
}
