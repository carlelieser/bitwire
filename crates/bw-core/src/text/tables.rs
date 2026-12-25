use std::ops::RangeInclusive;

use icu_properties::props::{
    CanonicalCombiningClass, ExtendedPictographic, GeneralCategory, GeneralCategoryGroup,
    GraphemeClusterBreak, JoiningType,
};
use icu_properties::{CodePointMapData, CodePointSetData};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Joining {
    Dual,
    Left,
    Right,
    Transparent,
    Other,
}

const INVISIBLE: GeneralCategoryGroup = GeneralCategoryGroup::Control
    .union(GeneralCategoryGroup::Format)
    .union(GeneralCategoryGroup::LineSeparator)
    .union(GeneralCategoryGroup::ParagraphSeparator);

pub(crate) fn is_invisible(character: char) -> bool {
    INVISIBLE.contains(CodePointMapData::<GeneralCategory>::new().get(character))
}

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

pub(crate) fn is_extend(character: char) -> bool {
    CodePointMapData::<GraphemeClusterBreak>::new().get(character) == GraphemeClusterBreak::Extend
}

/// So a client without these properties can apply the same rule
/// (`api/text-rule.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTables {
    pub invisible: Vec<[u32; 2]>,
    pub virama: Vec<[u32; 2]>,
    pub dual_joining: Vec<[u32; 2]>,
    pub left_joining: Vec<[u32; 2]>,
    pub right_joining: Vec<[u32; 2]>,
    pub transparent: Vec<[u32; 2]>,
    pub extended_pictographic: Vec<[u32; 2]>,
    pub extend: Vec<[u32; 2]>,
}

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
