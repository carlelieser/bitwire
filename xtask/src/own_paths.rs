//! The engine's own paths stay closed: this check keeps the ways in to a
//! closed type to its named constructors. bw-core runs no doctests, so a
//! source check stands in for a `compile_fail` one. Part of `check-layers`.
//!
//! It reads lines, not Rust, so some ways in go unseen, such as a type
//! alias or a macro that names a closed type, or an `impl` inside an inline
//! `mod`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use self::read::{
    attribute, declared_fn, declares_trait, derived_onto, derives, implemented, public_fn, renamed, returned,
    returns_closed, signature, takes_closed_mut, trait_name, trait_of,
};

mod read;

pub const CLOSED: &[(&str, &str)] = &[
    ("OwnPath", "crates/bw-core/src/own_path.rs"),
    ("Roots", "crates/bw-core/src/own_path.rs"),
    ("Location", "crates/bw-core/src/location.rs"),
];

/// The public functions that may return a closed type, by the type whose
/// `impl` holds them (empty for a free function), and name.
pub const CONSTRUCTORS: &[(&str, &str)] = &[
    ("", "locate"),
    ("Roots", "new"),
    ("Roots", "data"),
    ("Roots", "config"),
    ("Roots", "endpoint"),
    ("OwnPath", "join"),
];

/// The traits a closed type may implement or derive: none of them makes
/// one from anything but another.
pub const TRAITS: &[&str] = &["Clone", "Debug", "Display", "PartialEq", "Eq", "Hash"];

const SCANNED: &str = "crates/bw-core/src";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub why: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.path.display(), self.line, self.why)
    }
}

pub fn check(root: &Path) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for (name, home) in CLOSED {
        let text = fs::read_to_string(root.join(home))?;
        findings.extend(open_fields(Path::new(home), &text, name));
    }
    for path in rust_files(&root.join(SCANNED))? {
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let text = fs::read_to_string(&path)?;
        findings.extend(ways_in(&relative, &text));
    }
    findings.sort_by(|left, right| (&left.path, left.line).cmp(&(&right.path, right.line)));
    Ok(findings)
}

/// A public field would let any path in.
fn open_fields(path: &Path, text: &str, name: &str) -> Vec<Finding> {
    let opening = format!("pub struct {name} {{");
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| line.trim_start().starts_with(&opening))
    else {
        return vec![finding(
            path,
            0,
            format!("`{name}` is not a struct with named fields here"),
        )];
    };
    lines[start + 1..]
        .iter()
        .take_while(|line| line.trim() != "}")
        .enumerate()
        .filter(|(_, line)| line.trim_start().starts_with("pub"))
        .map(|(index, _)| finding(path, start + index + 2, format!("`{name}` has a public field")))
        .collect()
}

/// Where a line is: in the `impl` of the closed type `within`, if any, and
/// whether that block, or a `trait` block, is one whose methods may not
/// return a closed type, as a trait other than [`TRAITS`] could build one.
#[derive(Default)]
struct Block {
    within: String,
    is_trait: bool,
}

fn ways_in(path: &Path, text: &str) -> Vec<Finding> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect();
    let mut block = Block::default();
    let mut findings = Vec::new();
    for index in 0..lines.len() {
        let found = line_ways_in(&lines, index, &mut block);
        findings.extend(found.into_iter().map(|why| finding(path, index + 1, why)));
    }
    findings
}

fn line_ways_in(lines: &[&str], index: usize, block: &mut Block) -> Vec<String> {
    let line = lines[index];
    if line.starts_with("impl") || declares_trait(line) {
        let is_foreign = trait_name(line).is_some_and(|name| !TRAITS.contains(&name));
        *block = Block {
            within: implemented(line).unwrap_or_default(),
            is_trait: is_foreign || declares_trait(line),
        };
        let implements =
            trait_of(line).map(|(name, trait_name)| format!("`{name}` implements `{trait_name}`"));
        return implements.into_iter().collect();
    }
    if line == "}" {
        *block = Block::default();
        return Vec::new();
    }
    if let Some(name) = derived_onto(lines, index) {
        let attribute = attribute(&lines[index..]);
        let refused = derives(&attribute).filter(|trait_name| !TRAITS.contains(trait_name));
        return refused
            .map(|trait_name| format!("`{name}` derives `{trait_name}`"))
            .collect();
    }
    let imported = renamed(line).map(|closed| format!("`{closed}` is imported under another name"));
    let function = match block.is_trait {
        true => trait_way_in(&lines[index..], &block.within),
        false => public_way_in(&lines[index..], &block.within),
    };
    imported.into_iter().chain(function).collect()
}

fn public_way_in(lines: &[&str], within: &str) -> Option<String> {
    let name = public_fn(lines.first()?)?;
    let signature = signature(lines);
    let owner = if within.is_empty() {
        name.to_owned()
    } else {
        format!("{within}::{name}")
    };
    let compact: String = signature.split_whitespace().collect();
    let changes_self = !within.is_empty() && (compact.contains("mutself") || compact.contains("mutSelf"));
    if changes_self || takes_closed_mut(&compact) {
        return Some(format!("`{owner}` changes it in place"));
    }
    let is_closed = returns_closed(&returned(&signature), within);
    (is_closed && !CONSTRUCTORS.contains(&(within, name)))
        .then(|| format!("`{owner}` is not a named constructor"))
}

fn trait_way_in(lines: &[&str], within: &str) -> Option<String> {
    let name = declared_fn(lines.first()?)?;
    let is_closed = returns_closed(&returned(&signature(lines)), within);
    is_closed.then(|| format!("the trait method `{name}` returns a closed type"))
}

fn finding(path: &Path, line: usize, why: String) -> Finding {
    Finding {
        path: path.to_path_buf(),
        line,
        why,
    }
}

/// A test builds what it tests, so tests are left out.
fn rust_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if folder.is_dir() {
        collect(folder, &mut files)?;
    }
    Ok(files)
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if path.is_dir() {
            if name != "tests" {
                collect(&path, files)?;
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") && name != "tests.rs" {
            files.push(path);
        }
    }
    Ok(())
}
