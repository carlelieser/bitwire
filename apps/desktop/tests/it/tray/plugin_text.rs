//! What the Plugins submenu shows of a plugin's words: the rule the window
//! applies (`shownText`), read from the cases both sides share.

use bitwire_desktop::tray::plugins::{Listed, MAX_TEXT};
use serde_json::Value;

use super::plugins::{group, one, submenu_lines};

fn cases() -> Value {
    serde_json::from_str(include_str!("../../../../../api/plugin-ui-cases.json")).expect("the shared cases")
}

/// The label the menu shows for `raw`; empty when the item is not listed.
fn shown(raw: &str) -> String {
    one(raw).get(1).cloned().unwrap_or_default()
}

fn code(number: &Value) -> u32 {
    u32::try_from(number.as_u64().expect("a number")).expect("a code point")
}

fn is_listed(ranges: &[(u32, u32)], letter: char) -> bool {
    ranges
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&u32::from(letter)))
}

#[test]
fn cleans_a_label_as_the_shared_cases_say() {
    let all = cases();
    let labels = all["texts"]["labels"].as_array().expect("labels");
    assert!(!labels.is_empty());
    for case in labels {
        let (raw, expected) = (
            case["raw"].as_str().expect("raw"),
            case["shown"].as_str().expect("shown"),
        );
        assert_eq!(shown(raw), expected, "{}", case["about"]);
    }
}

#[test]
fn leaves_out_exactly_the_characters_the_shared_cases_list() {
    let all = cases();
    let ranges: Vec<(u32, u32)> = all["texts"]["unshown"]
        .as_array()
        .expect("unshown")
        .iter()
        .map(|range| (code(&range[0]), code(&range[1])))
        .collect();
    let letters: Vec<char> = (0..=0x10FFFF).filter_map(char::from_u32).collect();
    for chunk in letters.chunks(64) {
        let raw: String = chunk.iter().collect();
        let kept: String = chunk
            .iter()
            .filter(|letter| !is_listed(&ranges, **letter))
            .collect();
        assert_eq!(
            shown(&format!("[{raw}]")),
            format!("[{kept}]"),
            "from {:?}",
            chunk[0]
        );
    }
}

#[test]
fn decides_the_cut_on_what_is_left_after_cleaning() {
    let cut = format!("{}…", "a".repeat(MAX_TEXT - 1));
    let table = [
        ("invisible all through", "\u{200B}".repeat(400), String::new()),
        (
            "spaces after a word",
            format!("Go{}", " ".repeat(400)),
            "Go".to_owned(),
        ),
        ("invisible between the letters", "a\u{200B}".repeat(400), cut),
        (
            "invisible past the bound",
            format!("{}{}", "x".repeat(MAX_TEXT), "\u{200B}".repeat(400)),
            "x".repeat(MAX_TEXT),
        ),
    ];
    for (about, raw, expected) in table {
        assert_eq!(shown(&raw), expected, "{about}");
    }
}

#[test]
fn drops_an_item_whose_label_is_nothing_but_invisible() {
    let listed = Listed::clean(vec![group("Plug", &[("1.0", &"\u{200B}".repeat(400))])]);

    assert!(listed.is_empty());
}

#[test]
fn a_name_is_cleaned_as_a_label_is() {
    let lines = submenu_lines(vec![group("\u{202E}Git\u{200D}Hub  ", &[("1.0", "Go")])]);

    assert_eq!(lines, ["x GitHub", "Go"]);
}
