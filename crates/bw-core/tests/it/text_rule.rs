//! `api/text-rule.json` must hold the tables the rule for invisible
//! characters reads; a client without them reads that file. Run this test
//! with `BITWIRE_BLESS=1` to rewrite it after the tables change.

use std::path::PathBuf;

use bw_core::text::invisible::rule_tables;
use serde_json::{Map, Value};

const ABOUT: &str = "The Unicode tables the rule for invisible characters reads (ARCHITECTURE \u{a7}12.3), as code point ranges, first and last included: the general categories it removes (invisible: Cc, Cf, Zl, and Zp), Canonical_Combining_Class 9 (virama), each Joining_Type RFC 5892 Appendix A.1 reads (dualJoining D, leftJoining L, rightJoining R, transparent T), Extended_Pictographic, and Grapheme_Cluster_Break=Extend. Written by the bw-core text_rule test from the engine's own tables.";
const KEYS: [&str; 8] = [
    "invisible",
    "virama",
    "dualJoining",
    "leftJoining",
    "rightJoining",
    "transparent",
    "extendedPictographic",
    "extend",
];

fn committed_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/text-rule.json")
}

fn generated() -> Map<String, Value> {
    let Value::Object(mut document) = serde_json::to_value(rule_tables()).expect("serializes") else {
        panic!("the tables are an object");
    };
    document.insert("about".to_owned(), Value::from(ABOUT));
    document
}

/// One table to a line, so a change to the tables reads as a change to a line.
fn text_of(document: &Map<String, Value>) -> String {
    let lines: Vec<String> = std::iter::once("about")
        .chain(KEYS)
        .map(|key| format!("  \"{key}\": {}", document[key]))
        .collect();
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

#[test]
fn the_committed_tables_are_current() {
    let generated = generated();
    assert_eq!(generated.len(), KEYS.len() + 1, "every table is written");
    let path = committed_path();
    if std::env::var_os("BITWIRE_BLESS").is_some() {
        std::fs::write(&path, text_of(&generated)).expect("write the tables");
    }
    let text = std::fs::read_to_string(&path).expect("api/text-rule.json exists");
    let committed: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        committed == Value::Object(generated),
        "api/text-rule.json is stale; rerun the bw-core text_rule test with BITWIRE_BLESS=1"
    );
}

#[test]
fn the_tables_hold_the_characters_the_rule_names() {
    let tables = rule_tables();
    let holds = |ranges: &[[u32; 2]], code: u32| {
        ranges
            .iter()
            .any(|[first, last]| (*first..=*last).contains(&code))
    };
    assert!(holds(&tables.invisible, 0x200b));
    assert!(holds(&tables.invisible, 0x2029));
    assert!(!holds(&tables.invisible, 0x61));
    assert!(holds(&tables.virama, 0x94d));
    assert!(holds(&tables.dual_joining, 0x628));
    assert!(holds(&tables.right_joining, 0x627));
    assert!(holds(&tables.transparent, 0x64b));
    assert!(holds(&tables.extended_pictographic, 0x1f469));
    assert!(holds(&tables.extend, 0xfe0f));
    assert!(!holds(&tables.extend, 0x200d));
}
