//! The engine's own paths stay closed (A-141): an `OwnPath`, which the log
//! writes from `~`, is made only from the engine's roots, and the roots only
//! from the folders `location::locate` resolves. bw-core runs no doctests,
//! so this check stands in for a `compile_fail` one. Part of `check-layers`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Each closed type, and the one file that may build it.
pub const CLOSED: &[(&str, &str)] = &[
    ("OwnPath", "crates/bw-core/src/own_path.rs"),
    ("Roots", "crates/bw-core/src/own_path.rs"),
    ("Location", "crates/bw-core/src/location.rs"),
];

/// Where source is scanned for a closed type built elsewhere.
const SCANNED: &[&str] = &["crates", "bins", "apps"];

/// Folders never scanned: build output and dependencies.
const SKIPPED: &[&str] = &["target", "node_modules", ".git", "fuzz"];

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
    for path in rust_files(root)? {
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let text = fs::read_to_string(&path)?;
        findings.extend(built_outside(&relative, &text));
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

/// A closed type built by a struct literal outside its own file.
fn built_outside(relative: &Path, text: &str) -> Vec<Finding> {
    let others = CLOSED.iter().filter(|(_, home)| relative != Path::new(home));
    let mut findings = Vec::new();
    for (name, _) in others {
        let literal = format!("{name} {{");
        for (index, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if is_literal(code, &literal) {
                findings.push(finding(
                    relative,
                    index + 1,
                    format!("builds `{name}` outside its module"),
                ));
            }
        }
    }
    findings
}

/// `code` builds `literal`'s type, not declares, implements or returns it.
fn is_literal(code: &str, literal: &str) -> bool {
    code.match_indices(literal).any(|(at, _)| {
        let before = code[..at].trim_end();
        let is_whole_name =
            !before.ends_with(|character: char| character.is_alphanumeric() || character == '_');
        let is_declared = ["struct", "impl", "for", "enum", "->"]
            .iter()
            .any(|word| without_reference(before).ends_with(word));
        is_whole_name && !is_declared
    })
}

/// `before` without a reference's `&`, lifetime and `mut` at its end, so a
/// returned `&'a mut Roots` reads as the `Roots` it returns.
fn without_reference(before: &str) -> &str {
    let Some(at) = before.rfind('&') else {
        return before;
    };
    let reference = before[at + 1..].split_whitespace();
    let is_reference = reference
        .into_iter()
        .all(|word| word == "mut" || word.starts_with('\''));
    if is_reference {
        before[..at].trim_end()
    } else {
        before
    }
}

fn finding(path: &Path, line: usize, why: String) -> Finding {
    Finding {
        path: path.to_path_buf(),
        line,
        why,
    }
}

fn rust_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for folder in SCANNED {
        let folder = root.join(folder);
        if folder.is_dir() {
            collect(&folder, &mut files)?;
        }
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
            if !SKIPPED.contains(&name) {
                collect(&path, files)?;
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}
