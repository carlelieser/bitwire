//! The one rule for plugin text, read from the cases every client shares
//! (api/plugin-ui-cases.json, "texts").

use bw_core::plugin::text::{is_unshown, shown, shown_within};
use serde_json::Value;

/// The bound the cases' labels are cut at (PLUGINS §7.5).
const LABEL_CHARS: usize = 80;

fn texts() -> Value {
    let all: Value =
        serde_json::from_str(include_str!("../../../../api/plugin-ui-cases.json")).expect("cases");
    all["texts"].clone()
}

fn code(number: &Value) -> u32 {
    u32::try_from(number.as_u64().expect("a number")).expect("a code point")
}

#[test]
fn leaves_out_exactly_the_code_points_the_cases_list() {
    let ranges: Vec<(u32, u32)> = texts()["unshown"]
        .as_array()
        .expect("unshown")
        .iter()
        .map(|range| (code(&range[0]), code(&range[1])))
        .collect();
    for letter in (0..=0x10FFFF).filter_map(char::from_u32) {
        let is_listed = ranges
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&u32::from(letter)));
        assert_eq!(is_unshown(letter), is_listed, "{:#x}", u32::from(letter));
    }
}

#[test]
fn shows_each_label_as_the_cases_say() {
    for case in texts()["labels"].as_array().expect("labels") {
        let raw = case["raw"].as_str().expect("raw");
        let expected = case["shown"].as_str().expect("shown");
        assert_eq!(shown_within(raw, LABEL_CHARS), expected, "{}", case["about"]);
    }
}

#[test]
fn a_forged_line_stays_on_its_line() {
    assert_eq!(
        shown("ok\n[error] engine: \u{202e}gnp.exe"),
        "ok[error] engine: gnp.exe"
    );
}
