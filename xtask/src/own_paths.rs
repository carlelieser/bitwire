//! The engine's own paths stay closed (A-141, A-150): an `OwnPath`, which
//! the log writes from `~`, is made only from the engine's `Roots`, and the
//! roots only from a `Location`, which only `location::locate` makes. The
//! compiler keeps their fields private; this check keeps the ways in to the
//! named constructors, so a new one, such as `impl From<PathBuf> for
//! OwnPath`, fails. bw-core runs no doctests, so a source check stands in
//! for a `compile_fail` one. Part of `check-layers`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use self::read::{derived_onto, derives, implemented, public_fn, returned, returns_closed, trait_of};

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

/// Each public function in `text` that returns a closed type and is not a
/// named constructor, and each trait a closed type implements or derives
/// that is not one of [`TRAITS`].
fn ways_in(path: &Path, text: &str) -> Vec<Finding> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect();
    let mut findings = Vec::new();
    let mut within = String::new();
    for (index, line) in lines.iter().enumerate() {
        if line.starts_with("impl") {
            within = implemented(line).unwrap_or_default();
            if let Some((name, trait_name)) = trait_of(line) {
                findings.push(finding(
                    path,
                    index + 1,
                    format!("`{name}` implements `{trait_name}`"),
                ));
            }
        } else if *line == "}" {
            within.clear();
        } else if let Some(name) = derived_onto(&lines, index) {
            for trait_name in derives(line).filter(|trait_name| !TRAITS.contains(trait_name)) {
                findings.push(finding(
                    path,
                    index + 1,
                    format!("`{name}` derives `{trait_name}`"),
                ));
            }
        } else if let Some(owner) = unnamed_constructor(&lines[index..], &within) {
            findings.push(finding(
                path,
                index + 1,
                format!("`{owner}` is not a named constructor"),
            ));
        }
    }
    findings
}

/// The function the first of `lines` declares, named as `Type::name`, if
/// it is public, returns a closed type and is not one of [`CONSTRUCTORS`];
/// `within` is the closed type of the `impl` block it is in, if any.
fn unnamed_constructor(lines: &[&str], within: &str) -> Option<String> {
    let name = public_fn(lines.first()?)?;
    let is_closed = returns_closed(&returned(lines), within);
    if !is_closed || CONSTRUCTORS.contains(&(within, name)) {
        return None;
    }
    Some(if within.is_empty() {
        name.to_owned()
    } else {
        format!("{within}::{name}")
    })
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
