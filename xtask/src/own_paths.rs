//! The engine's own paths stay closed (A-141, A-150): an `OwnPath`, which
//! the log writes from `~`, is made only from the engine's `Roots`, and the
//! roots only from a `Location`, which only `location::locate` makes. The
//! compiler keeps their fields private; this check keeps the ways in to the
//! named constructors, so a new one, such as `impl From<PathBuf> for
//! OwnPath`, fails, and so do: a public function that takes one by `&mut`;
//! a trait's method that returns one; a `&'static` one returned; and a
//! closed type imported under another name. bw-core runs no doctests, so a
//! source check stands in for a `compile_fail` one. Part of `check-layers`.
//!
//! It reads lines, not Rust, so it does not see:
//! - an `impl` inside an inline `mod` (an indented `impl` line);
//! - a type alias or a macro that names a closed type;
//! - a `<OwnPath as …>` path;
//! - a `/* … */` comment between an attribute and its item;
//! - a `]` inside a multi-line attribute before its `derive(…)`, where the
//!   attribute is taken to end;
//! - a closed type carried out inside another type: a public field or
//!   variant of a type that is not closed (`pub struct Wrapped(pub
//!   OwnPath)` made by a public function), or a trait's associated type
//!   (`type Item = OwnPath`, returned as `Self::Item`);
//! - a change through `&mut` of a container of closed types (`&mut
//!   Vec<OwnPath>`), as `mut` must come right before the closed name;
//! - a returned reference whose lifetime is an argument's, which only
//!   `unsafe` code could fill with a new value;
//! - a free function named `locate` in another file, as a constructor is
//!   known by its name and its type's `impl`, not its file.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use self::read::{
    attribute, declared_fn, declares_trait, derived_onto, derives, implemented, public_fn, renamed, returned,
    returns_closed, signature, takes_closed_mut, trait_name, trait_of,
};

mod read;

/// Each closed type, and the file that declares it.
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

/// The crate whose source may build a closed type.
const SCANNED: &str = "crates/bw-core/src";

/// A way around the closed types, by file and line.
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

/// Every finding under `root`.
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

/// A public field of `name`'s struct in `text`, which would let any
/// path in.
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

/// Each public function in `text` that returns a closed type and is not a
/// named constructor, or changes one in place; each trait method that
/// returns one; each trait a closed type implements or derives that is not
/// one of [`TRAITS`]; and each closed type imported under another name.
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

/// Why the line at `index` is a way in, with `block` moved on past it.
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

/// Why the function the first of `lines` declares is a way in, named as
/// `Type::name`: it is public, and it changes a closed type in place, or
/// returns one and is not one of [`CONSTRUCTORS`]. `within` is the closed
/// type of the `impl` block it is in, if any.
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

/// Why the method of a trait, or of a trait's `impl`, that the first of
/// `lines` declares is a way in: it returns a closed type.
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

/// The crate's source files, its tests left out: a test builds what it
/// tests.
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
