//! The `sbom` task: one CycloneDX SBOM per release target, for the shipped
//! binaries only (ARCHITECTURE §15). One `cargo cyclonedx` run per
//! release target, with `--describe binaries`, `--spec-version` at the
//! highest version the tool offers ([`SPEC_VERSION`]) and `--target` for one
//! triple — never `all`. The tool has no output-path flag: it writes each
//! SBOM beside the manifest of the member it describes, named after the bin
//! target with a kind suffix (`bitwired_bin.cdx.json`). [`run_target`] moves
//! the four shipped SBOMs of that run to `target/sbom/<triple>/` as
//! `<binary>.cdx.json`, and [`tidy`] removes whatever the tool leaves beside
//! the other members' manifests. `release-check` fails when any of the
//! `BINARIES.len() * TARGETS.len()` expected files is missing or empty.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The CycloneDX spec version the tool is asked for: the highest
/// cargo-cyclonedx 0.5.10 offers (its `--help` lists 1.7 as the top).
pub const SPEC_VERSION: &str = "1.7";

/// The shipped binaries whose SBOMs are made (ARCHITECTURE §15).
pub const BINARIES: &[&str] = &["bitwired", "bitwire", "bitwire-desktop", "bitwire-nmhost"];

/// The six release targets of NFR-C1 (docs/ROADMAP.md; SPEC NFR-C1), the
/// same six the release workflow builds. Never `all`.
pub const TARGETS: &[&str] = &[
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
];

/// The pattern of the tool's output files.
pub const OUTPUT_PATTERN: &str = "*.cdx.json";

/// Folders the walk never enters: the build tree (which holds the SBOMs this
/// task keeps) and git's and pnpm's own folders.
const SKIPPED_FOLDERS: &[&str] = &["target", ".git", "node_modules"];

/// Where the SBOMs of one triple are written: `<root>/<triple>/`.
pub fn output_dir(root: &Path, triple: &str) -> PathBuf {
    root.join(triple)
}

/// The path of one expected SBOM: `<root>/<triple>/<binary>.cdx.json`.
pub fn sbom_path(root: &Path, triple: &str, binary: &str) -> PathBuf {
    output_dir(root, triple).join(format!("{binary}.cdx.json"))
}

/// A SBOM file the release must ship but does not.
#[derive(Debug, PartialEq, Eq)]
pub enum Finding {
    /// The file is not there.
    Missing(PathBuf),
    /// The file is there but holds nothing.
    Empty(PathBuf),
}

impl fmt::Display for Finding {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(path) => write!(out, "{} is missing", path.display()),
            Self::Empty(path) => write!(out, "{} is empty", path.display()),
        }
    }
}

/// The SBOM files `sbom` should have made under `root`: one per binary and
/// target, in target then binary order.
pub fn expected_files(root: &Path) -> Vec<PathBuf> {
    TARGETS
        .iter()
        .flat_map(|triple| BINARIES.iter().map(move |binary| sbom_path(root, triple, binary)))
        .collect()
}

/// The findings for the SBOMs under `root`: one per expected file that is
/// missing or empty, in [`expected_files`] order.
pub fn check(root: &Path) -> Vec<Finding> {
    expected_files(root)
        .into_iter()
        .filter_map(|file| {
            let length = match fs::metadata(&file) {
                Err(_) => return Some(Finding::Missing(file)),
                Ok(metadata) => metadata.len(),
            };
            (length == 0).then_some(Finding::Empty(file))
        })
        .collect()
}

/// The arguments of one `cargo cyclonedx` run: the highest spec version the
/// tool offers, binaries only, this one target. The tool has no package or
/// lock flag and no output path: it describes every bin of the workspace and
/// writes beside the manifests, so [`run_target`] moves the shipped SBOMs and
/// [`tidy`] removes the rest.
pub fn cyclonedx_args(triple: &str) -> Vec<String> {
    vec![
        "cyclonedx".to_owned(),
        format!("--spec-version={SPEC_VERSION}"),
        "--describe".to_owned(),
        "binaries".to_owned(),
        format!("--target={triple}"),
    ]
}

/// The file of `found` that is `binary`'s SBOM: the tool names each one
/// after its bin target with a kind suffix (`bitwired_bin.cdx.json`), so a
/// file is this binary's when its stem is the binary name or the binary name
/// before a `_`. Of several, the first in path order wins.
pub fn sbom_for(binary: &str, found: &[PathBuf]) -> Option<PathBuf> {
    let prefix = format!("{binary}_");
    found
        .iter()
        .filter(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem == binary || stem.starts_with(&prefix))
        })
        .min()
        .cloned()
}

/// Runs one `cargo cyclonedx` for `triple` at `root`, moves the SBOM of each
/// shipped binary into `out/<triple>/<binary>.cdx.json`, and returns those
/// paths. What the tool leaves beside the other members' manifests stays for
/// [`tidy`]. Fails when the run fails or a shipped binary's SBOM is not
/// there. The run is offline: a dependency the cache lacks is an error, not
/// a download.
pub fn run_target(root: &Path, triple: &str, out: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = output_dir(out, triple);
    fs::create_dir_all(&dir).map_err(|error| format!("create {}: {error}", dir.display()))?;
    let status = Command::new("cargo")
        .args(cyclonedx_args(triple))
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(root)
        .status()
        .map_err(|error| format!("could not run cargo-cyclonedx: {error}"))?;
    if !status.success() {
        return Err(format!("cargo cyclonedx for {triple} failed: {status}"));
    }
    let found = sbom_files(root);
    let mut made = Vec::new();
    for binary in BINARIES {
        let file = sbom_for(binary, &found).ok_or_else(|| {
            format!("cargo cyclonedx for {triple} made no {OUTPUT_PATTERN} for {binary}")
        })?;
        let dest = sbom_path(out, triple, binary);
        fs::rename(&file, &dest)
            .map_err(|error| format!("move {} to {}: {error}", file.display(), dest.display()))?;
        made.push(dest);
    }
    Ok(made)
}

/// The SBOM files the walk finds under `root`, sorted by path.
pub fn sbom_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = walk(root)
        .into_iter()
        .filter(|(path, is_dir)| !*is_dir && is_output(path))
        .map(|(path, _)| path)
        .collect();
    files.sort();
    files
}

/// Removes what `cargo cyclonedx` leaves beside the manifests: files whose
/// name ends in [`OUTPUT_PATTERN`] that are not in `kept`. Returns what it
/// removed, in path order. The tool writes files and creates no folders, so
/// none are removed.
pub fn tidy(root: &Path, kept: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    remove_pattern(root, kept)
}

fn remove_pattern(root: &Path, kept: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut removed = Vec::new();
    for (path, is_dir) in walk(root) {
        if is_dir || !is_output(&path) || kept.contains(&path) {
            continue;
        }
        fs::remove_file(&path).map_err(|error| format!("remove {}: {error}", path.display()))?;
        removed.push(path);
    }
    removed.sort();
    Ok(removed)
}

/// Every entry under `root`, depth first, with whether it is a folder. The
/// [`SKIPPED_FOLDERS`] are never entered.
fn walk(root: &Path) -> Vec<(PathBuf, bool)> {
    let mut found = Vec::new();
    walk_into(root, &mut found);
    found
}

fn walk_into(dir: &Path, found: &mut Vec<(PathBuf, bool)>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir
            && entry
                .file_name()
                .to_str()
                .is_some_and(|name| SKIPPED_FOLDERS.contains(&name))
        {
            continue;
        }
        found.push((path.clone(), is_dir));
        if is_dir {
            walk_into(&path, found);
        }
    }
}

fn is_output(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".cdx.json"))
}