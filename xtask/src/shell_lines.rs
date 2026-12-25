//! The desktop shell writes to the terminal only through its `logged`
//! module (#296), so one sink sees every line the shell writes: any of
//! [`CALLS`] in `apps/desktop/src` outside `logged.rs` (or a `logged`
//! folder) fails. Test code is left out: a `tests.rs` or `*_tests.rs`
//! file, a `tests` folder, and an inline `#[cfg(test)] mod … {` block up
//! to the `}` that closes it at the same indent. Part of `check-layers`.
//!
//! It reads lines, not Rust, so it does not see:
//! - a call split across lines between its name and its `!` or `(`;
//! - a write through a macro of the shell's own, or through a writer it was
//!   handed (`std::io::Write` on an `impl Write`);
//! - a call after a `//` on its line, as in a link inside a string;
//!
//! and it counts a call named inside a string literal.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The calls that write to the terminal, or take a handle that does.
pub const CALLS: &[&str] = &[
    "eprintln!",
    "eprint!",
    "println!",
    "print!",
    "dbg!",
    "stderr()",
    "stdout()",
];

/// The shell's source.
const SCANNED: &str = "apps/desktop/src";

/// The module that writes the shell's lines: `logged.rs`, or a folder.
const LOGGED: &str = "logged";

/// A direct write to the terminal, by file and line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectWrite {
    pub path: PathBuf,
    pub line: usize,
    pub call: &'static str,
}

impl fmt::Display for DirectWrite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}: `{}` writes to the terminal directly; write through `logged` (`said`, `failed`, or `reported`)",
            self.path.display(),
            self.line,
            self.call
        )
    }
}

/// Every direct write in the shell's source under `root`.
pub fn check(root: &Path) -> io::Result<Vec<DirectWrite>> {
    let scanned = root.join(SCANNED);
    let mut found = Vec::new();
    for path in rust_files(&scanned)? {
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let text = fs::read_to_string(&path)?;
        found.extend(writes(&relative, &text));
    }
    found.sort_by(|left, right| (&left.path, left.line).cmp(&(&right.path, right.line)));
    Ok(found)
}

/// Each call of [`CALLS`] in `text`, the file `path`, outside test code
/// and comments.
fn writes(path: &Path, text: &str) -> Vec<DirectWrite> {
    let mut tests = TestBlock::default();
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if tests.holds(line) {
            continue;
        }
        let code = line.split("//").next().unwrap_or_default();
        found.extend(calls_in(code).map(|call| DirectWrite {
            path: path.to_path_buf(),
            line: index + 1,
            call,
        }));
    }
    found
}

/// Each of [`CALLS`] in `code` that is not the end of a longer name.
fn calls_in(code: &str) -> impl Iterator<Item = &'static str> + '_ {
    CALLS.iter().copied().filter(move |call| {
        code.match_indices(call).any(|(at, _)| {
            let before = code[..at].chars().next_back();
            !before.is_some_and(|character| character.is_alphanumeric() || character == '_')
        })
    })
}

/// Where an inline `#[cfg(test)]` module is, line by line.
#[derive(Default)]
struct TestBlock {
    /// The line that closes the module being read: its indent and `}`.
    closing: Option<String>,
    /// The last line was `#[cfg(test)]`, or an attribute after it.
    is_after_cfg_test: bool,
}

impl TestBlock {
    /// Whether `line` is in a test module, or opens or closes one.
    fn holds(&mut self, line: &str) -> bool {
        if let Some(closing) = &self.closing {
            if line == closing {
                self.closing = None;
            }
            return true;
        }
        let trimmed = line.trim_start();
        let is_module = trimmed.starts_with("mod ") && trimmed.ends_with('{');
        if self.is_after_cfg_test && is_module {
            let indent = &line[..line.len() - trimmed.len()];
            self.closing = Some(format!("{indent}}}"));
            self.is_after_cfg_test = false;
            return true;
        }
        let is_attribute = trimmed.starts_with("#[");
        self.is_after_cfg_test = trimmed == "#[cfg(test)]" || (self.is_after_cfg_test && is_attribute);
        false
    }
}

/// The shell's source files, its tests and the `logged` module left out.
fn rust_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if folder.is_dir() {
        collect(folder, folder, &mut files)?;
    }
    Ok(files)
}

fn collect(scanned: &Path, folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let is_logged = folder == scanned && path.file_stem().is_some_and(|stem| stem == LOGGED);
        let is_test = name == "tests" || name == "tests.rs" || name.ends_with("_tests.rs");
        if is_logged || is_test {
            continue;
        }
        if path.is_dir() {
            collect(scanned, &path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}
