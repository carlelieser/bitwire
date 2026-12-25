//! Ways around the closed types that a line check could miss, each seen
//! refused.

use std::path::PathBuf;

use super::{LOCATION, LOCATION_FILE, STYLE_FILE, closed_tree, found, found_with, line_of_added, write};

/// The findings once `location.rs` has `attributes` above its struct.
fn found_on_location(attributes: &str) -> Vec<(PathBuf, usize)> {
    let tree = closed_tree();
    let derived = LOCATION.replace(
        "pub struct Location {",
        &format!("{attributes}pub struct Location {{"),
    );
    write(tree.path(), LOCATION_FILE, &derived);
    found(tree.path())
}

/// The findings once `style.rs` holds `text`.
fn found_in_style(text: &str) -> Vec<(PathBuf, usize)> {
    let tree = closed_tree();
    write(tree.path(), STYLE_FILE, text);
    found(tree.path())
}

fn in_style(line: usize) -> Vec<(PathBuf, usize)> {
    vec![(PathBuf::from(STYLE_FILE), line)]
}

#[test]
fn a_derive_above_a_doc_comment_or_a_blank_line_is_refused() {
    let cases = [
        "#[derive(Default)]\n/// The engine's folders.\n#[derive(Clone, PartialEq, Eq)]\n",
        "#[cfg_attr(test, derive(serde::Deserialize))]\n/// The engine's folders.\n",
        "#[derive(Default)]\n\n",
    ];

    let (found, expected): (Vec<_>, Vec<_>) = cases
        .into_iter()
        .map(|attributes| {
            (
                found_on_location(attributes),
                vec![(PathBuf::from(LOCATION_FILE), 1)],
            )
        })
        .unzip();

    assert_eq!(found, expected);
}

#[test]
fn a_second_derive_in_one_cfg_attr_is_refused() {
    let found = found_on_location("#[cfg_attr(test, derive(Clone), derive(Default))]\n");

    assert_eq!(found, [(PathBuf::from(LOCATION_FILE), 1)]);
}

#[test]
fn a_closed_type_imported_under_another_name_is_refused() {
    let cases = [
        (
            "use super::OwnPath as Logged;\n\nimpl From<PathBuf> for Logged {\n}\n",
            1,
        ),
        ("use super::{\n    Roots,\n    OwnPath as Logged,\n};\n", 3),
        ("pub use crate::location::Location as Place;\n", 1),
    ];

    let (found, expected): (Vec<_>, Vec<_>) = cases
        .into_iter()
        .map(|(text, line)| (found_in_style(text), in_style(line)))
        .unzip();

    assert_eq!(found, expected);
}

#[test]
fn a_trait_method_that_builds_a_closed_type_is_refused() {
    let cases = [
        (
            "impl TryInto<OwnPath> for PathBuf {\n    type Error = ();\n\n    fn try_into(self) -> Result<OwnPath, ()> {\n        todo!()\n    }\n}\n",
            4,
        ),
        ("pub trait Own {\n    fn own(self) -> OwnPath;\n}\n", 2),
    ];

    let (found, expected): (Vec<_>, Vec<_>) = cases
        .into_iter()
        .map(|(text, line)| (found_in_style(text), in_style(line)))
        .unzip();

    assert_eq!(found, expected);
}

#[test]
fn a_static_reference_to_a_closed_type_is_refused() {
    let found = found_in_style("pub fn leaked(path: PathBuf) -> &'static OwnPath {\n    todo!()\n}\n");

    assert_eq!(found, in_style(1));
}

#[test]
fn a_change_through_another_function_is_refused() {
    let in_own_path = "\nimpl OwnPath {\n    pub fn set(self: &mut Self) {\n    }\n}\n";
    let cases = [
        ("pub fn rename(path: &mut OwnPath) {\n}\n", 1),
        (
            "impl Home {\n    pub fn bend(&self, roots: &'_ mut Roots) {\n    }\n}\n",
            2,
        ),
    ];

    let (mut found, mut expected): (Vec<_>, Vec<_>) = cases
        .into_iter()
        .map(|(text, line)| (found_in_style(text), in_style(line)))
        .unzip();
    found.push(found_with(in_own_path));
    expected.push(vec![line_of_added(3)]);

    assert_eq!(found, expected);
}
