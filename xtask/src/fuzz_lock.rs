//! The fuzz crate's lock holds no version of a crate that the workspace
//! lock does not hold, so a pin in the workspace (#375's `zip`) holds in
//! fuzz builds too (#423).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use serde::Deserialize;

pub const WORKSPACE_LOCK: &str = "Cargo.lock";
pub const FUZZ_LOCK: &str = "fuzz/Cargo.lock";

/// The versions of each crate a `Cargo.lock` holds, by name.
#[derive(Debug, Default)]
pub struct Lock {
    versions: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Deserialize)]
struct LockFile {
    #[serde(default)]
    package: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
}

impl Lock {
    /// Reads the text of a `Cargo.lock`.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let file: LockFile = toml::from_str(text)?;
        let mut versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for package in file.package {
            versions
                .entry(package.name)
                .or_default()
                .insert(package.version);
        }
        Ok(Self { versions })
    }
}

/// A crate in both locks whose fuzz versions are not all in the workspace
/// lock.
#[derive(Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub name: String,
    pub workspace: Vec<String>,
    pub fuzz: Vec<String>,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{}: {FUZZ_LOCK} has {}, {WORKSPACE_LOCK} has {}",
            self.name,
            self.fuzz.join(", "),
            self.workspace.join(", ")
        )
    }
}

/// The crates in both locks for which `fuzz` holds a version `workspace`
/// does not, by name. A crate in only one lock is not compared.
pub fn mismatches(workspace: &Lock, fuzz: &Lock) -> Vec<Mismatch> {
    fuzz.versions
        .iter()
        .filter_map(|(name, fuzz_versions)| {
            let workspace_versions = workspace.versions.get(name)?;
            let is_matched = fuzz_versions.is_subset(workspace_versions);
            (!is_matched).then(|| Mismatch {
                name: name.clone(),
                workspace: workspace_versions.iter().cloned().collect(),
                fuzz: fuzz_versions.iter().cloned().collect(),
            })
        })
        .collect()
}

/// The mismatches between the two locks of the tree at `root`.
pub fn check(root: &Path) -> Result<Vec<Mismatch>, String> {
    let workspace = load(root, WORKSPACE_LOCK)?;
    let fuzz = load(root, FUZZ_LOCK)?;
    Ok(mismatches(&workspace, &fuzz))
}

fn load(root: &Path, relative: &str) -> Result<Lock, String> {
    let text =
        fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))?;
    Lock::parse(&text).map_err(|error| format!("{relative}: {error}"))
}
