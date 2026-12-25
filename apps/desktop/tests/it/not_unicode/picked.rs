//! U1, U3, U6: what the folder and file pickers hand the windows.

use std::path::PathBuf;

use bitwire_desktop::picked::Picked;
use serde_json::json;

use super::not_text;

#[test]
fn a_picked_path_that_isnt_valid_text_is_not_unicode() {
    assert_eq!(Picked::of(PathBuf::from(not_text())), Picked::NotUnicode);
}

#[test]
fn not_unicode_reaches_the_window_as_its_kind_alone() {
    let sent = serde_json::to_value(Picked::of(PathBuf::from(not_text()))).expect("json");

    assert_eq!(sent, json!({ "kind": "not_unicode" }));
}

/// A name that holds U+FFFD itself is valid text, and the person's own.
#[test]
fn a_path_that_is_valid_text_reaches_the_window_unchanged() {
    for path in ["/Users/ada/Téléchargements/日本", "/tmp/a\u{FFFD}b"] {
        let sent = serde_json::to_value(Picked::of(PathBuf::from(path))).expect("json");

        assert_eq!(sent, json!({ "kind": "chosen", "path": path }), "{path}");
    }
}
