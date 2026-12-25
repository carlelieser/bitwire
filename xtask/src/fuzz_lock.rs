//! The fuzz crate's lock holds no (source, version) pair of a crate that
//! the workspace lock does not hold for that same source, so a pin in the
//! workspace (#375's `zip`) holds in fuzz builds too (#423). A lock entry
//! with no `source` is a path crate, and its source is `"path"`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use serde::Deserialize;

pub const WORKSPACE_LOCK: &str = "Cargo.lock";
pub const FUZZ_LOCK: &str = "fuzz/Cargo.lock";

/// The versions of each crate a `Cargo.lock` holds, by name and then by
/// source. A crate whose lock entry has no `source` is a path crate, and
/// its source is the string `"path"`.
#[derive(Debug, Default)]
pub struct Lock {
    versions: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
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
    #[serde(default)]
    source: Option<String>,
}

impl Lock {
    /// Reads the text of a `Cargo.lock`.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let file: LockFile = toml::from_str(text)?;
        let mut versions: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
        for package in file.package {
            let source = package.source.unwrap_or_else(|| "path".to_owned());
            versions
                .entry(package.name)
                .or_default()
                .entry(source)
                .or_default()
                .insert(package.version);
        }
        Ok(Self { versions })
    }
}

/// A crate in both locks for which `fuzz` holds a (source, version) pair the
/// workspace lock does not hold for that same source.
#[derive(Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub name: String,
    pub workspace_sources: Vec<String>,
    pub fuzz_sources: Vec<String>,
    pub workspace: Vec<String>,
    pub fuzz: Vec<String>,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.workspace_sources == self.fuzz_sources {
            write!(
                out,
                "{}: {FUZZ_LOCK} has {}, {WORKSPACE_LOCK} has {}",
                self.name,
                self.fuzz.join(", "),
                self.workspace.join(", ")
            )
        } else {
            write!(
                out,
                "{}: {FUZZ_LOCK} has {} from {}, {WORKSPACE_LOCK} has {} from {}",
                self.name,
                self.fuzz.join(", "),
                self.fuzz_sources.join(", "),
                self.workspace.join(", "),
                self.workspace_sources.join(", ")
            )
        }
    }
}

/// The crates in both locks for which `fuzz` holds a (source, version) pair
/// `workspace` does not hold for that same source: a source `workspace`
/// does not have for that name, or a version it lacks under a source both
/// share. A crate in only one lock is not compared.
pub fn mismatches(workspace: &Lock, fuzz: &Lock) -> Vec<Mismatch> {
    fuzz.versions
        .iter()
        .filter_map(|(name, fuzz_sources)| {
            let workspace_sources = workspace.versions.get(name)?;
            let is_matched = fuzz_sources.iter().all(|(source, fuzz_versions)| {
                workspace_sources
                    .get(source)
                    .is_some_and(|workspace_versions| fuzz_versions.is_subset(workspace_versions))
            });
            (!is_matched).then(|| Mismatch {
                name: name.clone(),
                workspace_sources: workspace_sources.keys().cloned().collect(),
                fuzz_sources: fuzz_sources.keys().cloned().collect(),
                workspace: all_versions(workspace_sources),
                fuzz: all_versions(fuzz_sources),
            })
        })
        .collect()
}

fn all_versions(by_source: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    by_source
        .values()
        .flatten()
        .cloned()
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect()
}

/// The mismatches between the two locks of the tree at `root`.
pub fn check(root: &Path) -> Result<Vec<Mismatch>, String> {
    let workspace = load(root, WORKSPACE_LOCK)?;
    let fuzz = load(root, FUZZ_LOCK)?;
    Ok(mismatches(&workspace, &fuzz))
}

fn load(root: &Path, relative: &str) -> Result<Lock, String> {
    let text = fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))?;
    Lock::parse(&text).map_err(|error| format!("{relative}: {error}"))
}
