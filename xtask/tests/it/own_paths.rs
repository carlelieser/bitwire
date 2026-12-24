//! The check that the engine's own paths stay closed (A-141).

use std::fs;
use std::path::{Path, PathBuf};

use xtask::own_paths::{Finding, check};

const OWN_PATH: &str = "pub struct OwnPath {
    path: PathBuf,
    home: Home,
}

pub struct Roots {
    data: PathBuf,
}

impl Roots {
    fn own(&self) -> OwnPath {
        OwnPath { path: self.data.clone(), home: Home }
    }
}
";

const LOCATION: &str = "pub struct Location {
    data: PathBuf,
}

pub fn locate() -> Location {
    Location { data: PathBuf::new() }
}
";

/// A tree whose closed types are closed, and a crate that uses them.
fn closed_tree(user: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    write(root.path(), "crates/bw-core/src/own_path.rs", OWN_PATH);
    write(root.path(), "crates/bw-core/src/location.rs", LOCATION);
    write(root.path(), "crates/bw-engine/src/lib.rs", user);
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

#[test]
fn closed_types_used_through_their_constructors_pass() {
    let user = "impl fmt::Display for OwnPath {}\nfn of(roots: &Roots) -> OwnPath { roots.data() }\n\
        fn roots(&self) -> &Roots { &self.roots }\nfn mine<'a>(&'a mut self) -> &'a mut Roots { &mut self.roots }\n";
    let tree = closed_tree(user);

    assert_eq!(found(tree.path()), []);
}

#[test]
fn a_public_field_opens_the_type() {
    let tree = closed_tree("");
    let opened = LOCATION.replace("    data: PathBuf,", "    pub data: PathBuf,");
    write(tree.path(), "crates/bw-core/src/location.rs", &opened);

    assert_eq!(
        found(tree.path()),
        [(PathBuf::from("crates/bw-core/src/location.rs"), 2)]
    );
}

#[test]
fn a_closed_type_built_in_another_file_is_found() {
    let user = format!(
        "fn sneak(path: PathBuf) -> OwnPath {{\n    {} path, home }}\n}}\n",
        "OwnPath {"
    );
    let tree = closed_tree(&user);

    assert_eq!(
        found(tree.path()),
        [(PathBuf::from("crates/bw-engine/src/lib.rs"), 2)]
    );
}
