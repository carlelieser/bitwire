//! The one rule for how much a result lists: the first entries, within a
//! count and a size, each encoded once.

use std::cell::Cell;

use bw_core::api::add::MAX_ADD_ROWS;
use bw_core::api::listing::{Listing, MAX_LISTED, MAX_LISTED_BYTES, MAX_LISTED_IDS, encoded_len};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

/// `"ab"`: four bytes as JSON.
const ENTRY: &str = "ab";

fn entries(count: usize) -> Vec<&'static str> {
    vec![ENTRY; count]
}

#[test]
fn the_engines_rule_lists_a_thousand_entries_within_four_mebibytes() {
    let rule = Listing::default();

    assert_eq!((rule.max_entries, rule.max_bytes), (MAX_LISTED, MAX_LISTED_BYTES));
    assert_eq!((MAX_LISTED, MAX_LISTED_BYTES), (1_000, 4 * 1024 * 1024));
    assert_eq!(rule.max_ids, MAX_LISTED_IDS);
}

// An add's ids are every one of its jobs.
const _: () = assert!(MAX_ADD_ROWS <= MAX_LISTED_IDS);

#[test]
fn ids_stop_at_their_count_in_order() {
    let rule = Listing {
        max_ids: 2,
        ..Listing::default()
    };

    let ids = ["c", "a", "b"].map(String::from);

    assert_eq!(rule.first_ids(ids), ["c", "a"]);
}

#[test]
fn a_list_stops_at_its_count() {
    let rule = Listing {
        max_entries: 3,
        max_bytes: MAX_LISTED_BYTES,
        ..Listing::default()
    };

    assert_eq!(rule.first(entries(5)).expect("listed").len(), 3);
}

#[test]
fn a_list_takes_entries_up_to_its_bytes_exactly_and_no_further() {
    // `["ab","ab","ab"]`: two brackets, three entries, two commas.
    let fitting = 2 + 3 * 4 + 2;
    let rule = Listing {
        max_entries: MAX_LISTED,
        max_bytes: fitting,
        ..Listing::default()
    };

    let listed = rule.first(entries(5)).expect("listed");
    let short = Listing {
        max_bytes: fitting - 1,
        ..rule
    };

    assert_eq!(listed, vec![json!(ENTRY); 3]);
    assert_eq!(encoded_len(&listed), fitting);
    // A byte short, the commas between them leave room for two.
    assert_eq!(short.first(entries(5)).expect("listed").len(), 2);
}

#[test]
fn an_entry_larger_than_the_bytes_lists_nothing() {
    let rule = Listing {
        max_entries: MAX_LISTED,
        max_bytes: 5,
        ..Listing::default()
    };

    assert!(rule.first(entries(1)).expect("listed").is_empty());
}

/// An entry that counts how often it is encoded.
struct Counted<'a>(&'a Cell<usize>);

impl Serialize for Counted<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.set(self.0.get() + 1);
        serializer.serialize_str(ENTRY)
    }
}

#[test]
fn each_listed_entry_is_encoded_once_into_the_message_that_carries_it() {
    let encodings = Cell::new(0);
    let rule = Listing {
        max_entries: 4,
        max_bytes: MAX_LISTED_BYTES,
        ..Listing::default()
    };

    let listed = rule.first((0..4).map(|_| Counted(&encodings))).expect("listed");
    let message = serde_json::to_vec(&Value::Array(listed)).expect("a message");

    assert_eq!(encodings.get(), 4);
    assert_eq!(message.len(), 2 + 4 * 4 + 3);
}
