//! The check that the engine's own paths stay closed (A-141, A-150).

use std::fs;
use std::path::{Path, PathBuf};

use xtask::own_paths::{Finding, check};

mod blind_spots;

const OWN_PATH: &str = "#[derive(Clone, PartialEq, Eq)]
pub struct Roots {
    data: PathBuf,
}

impl Roots {
    /// The only constructor.
    pub fn new(location: &Location, home: Home) -> Self {
        Self { data: location.data().to_path_buf() }
    }

    pub fn data(&self) -> OwnPath {
        self.own(&self.data)
    }

    pub fn endpoint(
        &self,
    ) -> OwnPath {
        self.own(&self.data)
    }

    fn own(&self, path: &Path) -> OwnPath {
        OwnPath { path: path.to_path_buf() }
    }
}

impl fmt::Debug for Roots {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(\"Roots\")
    }
}

#[derive(
    Clone,
    PartialEq,
    Eq,
)]
pub struct OwnPath {
    path: PathBuf,
}

impl OwnPath {
    pub fn join(&self, name: &'static str) -> Self {
        Self { path: self.path.join(name) }
    }

    fn touch(&mut self) {
        self.path.push(\"x\");
    }

    pub fn full(&self) -> &Path {
        &self.path
    }
}

impl fmt::Display for OwnPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(\"~\")
    }
}

pub struct Home(Option<PathBuf>);

impl Home {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self(path)
    }
}
";

const LOCATION: &str = "pub struct Location {
    data: PathBuf,
}

impl Location {
    pub fn data(&self) -> &Path {
        &self.data
    }
}

pub fn locate(surroundings: &Surroundings, explicit: Option<&Path>) -> Option<Location> {
    None
}
";

const OWN_PATH_FILE: &str = "crates/bw-core/src/own_path.rs";
const LOCATION_FILE: &str = "crates/bw-core/src/location.rs";
const STYLE_FILE: &str = "crates/bw-core/src/own_path/style.rs";

/// A tree whose closed types are closed.
fn closed_tree() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    write(root.path(), OWN_PATH_FILE, OWN_PATH);
    write(root.path(), "crates/bw-core/src/location.rs", LOCATION);
    write(
        root.path(),
        "crates/bw-core/src/own_path/tests.rs",
        "pub fn roots() -> Roots { todo!() }\n",
    );
    root
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}

fn found(root: &Path) -> Vec<(PathBuf, usize)> {
    let findings = check(root).expect("the check runs");
    findings
        .into_iter()
        .map(|Finding { path, line, .. }| (path, line))
        .collect()
}

/// The findings once `own_path.rs` has `added` at its end.
fn found_with(added: &str) -> Vec<(PathBuf, usize)> {
    let tree = closed_tree();
    write(tree.path(), OWN_PATH_FILE, &format!("{OWN_PATH}{added}"));
    found(tree.path())
}

/// The line of `own_path.rs` that `added`'s line `at`, from 1, lands on.
fn line_of_added(at: usize) -> (PathBuf, usize) {
    (PathBuf::from(OWN_PATH_FILE), OWN_PATH.lines().count() + at)
}

#[test]
fn the_named_constructors_and_their_traits_pass() {
    let tree = closed_tree();

    assert_eq!(found(tree.path()), []);
}

#[test]
fn a_public_field_opens_the_type() {
    let tree = closed_tree();
    let opened = LOCATION.replace("    data: PathBuf,", "    pub data: PathBuf,");
    write(tree.path(), "crates/bw-core/src/location.rs", &opened);

    assert_eq!(
        found(tree.path()),
        [(PathBuf::from("crates/bw-core/src/location.rs"), 2)]
    );
}

#[test]
fn a_new_public_constructor_is_refused() {
    let added = "\nimpl OwnPath {\n    pub fn of(path: PathBuf) -> Self {\n        Self { path }\n    }\n}\n";

    assert_eq!(found_with(added), [line_of_added(3)]);
}

#[test]
fn a_new_free_function_that_returns_a_closed_type_is_refused() {
    let added = "\npub(crate) fn roots_at(path: &Path) -> Option<Roots> {\n    None\n}\n";

    assert_eq!(found_with(added), [line_of_added(2)]);
}

#[test]
fn a_constructor_in_another_file_of_the_crate_is_refused() {
    let tree = closed_tree();
    let style = "pub fn anywhere(path: PathBuf) -> OwnPath {\n    todo!()\n}\n";
    write(tree.path(), "crates/bw-core/src/own_path/style.rs", style);

    assert_eq!(
        found(tree.path()),
        [(PathBuf::from("crates/bw-core/src/own_path/style.rs"), 1)]
    );
}

#[test]
fn a_conversion_trait_is_refused() {
    for added in [
        "\nimpl From<PathBuf> for OwnPath {\n",
        "\nimpl TryFrom<&Path> for Roots {\n",
        "\nimpl std::str::FromStr for OwnPath {\n",
        "\nimpl Default for Roots {\n",
        "\nimpl<'de> serde::Deserialize<'de> for OwnPath {\n",
    ] {
        assert_eq!(found_with(&format!("{added}}}\n")), [line_of_added(2)], "{added}");
    }
}

#[test]
fn a_derived_constructor_is_refused() {
    for derive in ["Default", "serde::Deserialize"] {
        let tree = closed_tree();
        let derived = LOCATION.replace(
            "pub struct Location {",
            &format!("#[derive(Clone, {derive})]\npub struct Location {{"),
        );
        write(tree.path(), "crates/bw-core/src/location.rs", &derived);

        assert_eq!(
            found(tree.path()),
            [(PathBuf::from("crates/bw-core/src/location.rs"), 1)],
            "{derive}"
        );
    }
}

#[test]
fn a_path_qualified_impl_in_a_child_module_is_refused() {
    let cases = [
        ("impl From<PathBuf> for super::OwnPath {\n}\n", 1),
        (
            "impl super::OwnPath {\n    pub fn of(path: PathBuf) -> Self {\n        todo!()\n    }\n}\n",
            2,
        ),
    ];

    let (found, expected): (Vec<_>, Vec<_>) = cases
        .into_iter()
        .map(|(style, line)| {
            let tree = closed_tree();
            write(tree.path(), STYLE_FILE, style);
            (found(tree.path()), vec![(PathBuf::from(STYLE_FILE), line)])
        })
        .unzip();

    assert_eq!(found, expected);
}

#[test]
fn a_public_mutator_is_refused() {
    let added = "\nimpl OwnPath {\n    pub fn set_path(&mut self, path: PathBuf) {\n        self.path = path;\n    }\n}\n";

    assert_eq!(found_with(added), [line_of_added(3)]);
}

#[test]
fn a_derive_over_several_lines_or_under_cfg_attr_is_refused() {
    let cases = [
        ("#[derive(\n    Clone,\n    Default,\n)]\n", 1),
        ("#[cfg_attr(test, derive(Default))]\n", 1),
        (
            "#[derive(Clone)]\n#[cfg_attr(\n    feature = \"serde\",\n    derive(serde::Deserialize)\n)]\n",
            2,
        ),
    ];

    let (found, expected): (Vec<_>, Vec<_>) = cases
        .into_iter()
        .map(|(attributes, line)| {
            let tree = closed_tree();
            let derived = LOCATION.replace(
                "pub struct Location {",
                &format!("{attributes}pub struct Location {{"),
            );
            write(tree.path(), LOCATION_FILE, &derived);
            (found(tree.path()), vec![(PathBuf::from(LOCATION_FILE), line)])
        })
        .unzip();

    assert_eq!(found, expected);
}
