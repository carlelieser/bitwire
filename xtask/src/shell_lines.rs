//! The desktop shell writes to the terminal only through its `logged`
//! module (#296), so one sink sees every line the shell writes: any of
//! [`CALLS`] in `apps/desktop/src` outside `logged.rs` (or a `logged`
//! folder) fails. Test code is left out: a `tests.rs` or `*_tests.rs`
//! file, a `tests` folder, and an inline `#[cfg(test)] mod … {` block up
//! to where its braces balance. A block that does not end there on a `}`
//! line at its `mod` line's indent, or never ends, fails, as the check
//! cannot tell where its test code ends. A missing or
//! empty `apps/desktop/src` fails too. Part of `check-layers`: a structural
//! guard on the shell's output paths, not a pattern over free text
//! (A-141 (d)).
//!
//! It is a structural guard, not a proof. It reads lines, not Rust, so it
//! does not see:
//! - a call split across lines between its name and its `!` or `(`;
//! - a write through a macro of the shell's own, or through a writer it was
//!   handed (`std::io::Write` on an `impl Write`);
//! - a call after a `//` on its line, as in a link inside a string;
//! - a renamed import (`use std::io::stderr as err`, `use std::eprintln as
//!   e`), or `io::stderr` used as a value (`let open = io::stderr;`);
//! - a write to the raw descriptor (`libc::write(2, …)`,
//!   `File::from_raw_fd(2)`, opening `/dev/stderr`);
//! - a panic's message, which the default hook `bw_crash` chains to writes
//!   to stderr (#301);
//! - a child process that inherits the shell's stdio;
//! - test code it knows by file name only (`tests/`, `tests.rs`,
//!   `*_tests.rs`), so a file so named must be declared only under
//!   `#[cfg(test)]`.
//!
//! It counts a call named inside a string literal, and it counts braces in
//! literals and after `//`, so a test module whose literals hold a lone
//! brace (`'{'`) fails loudly: move such a literal into a `const` outside
//! the module, or into a `*_tests.rs` file.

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

/// The finding's `call` for a test module whose end is not found.
pub const UNCLOSED: &str = "#[cfg(test)] mod";

/// A direct write to the terminal, by file and line; or, as [`UNCLOSED`],
/// a test module the check cannot find the end of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectWrite {
    pub path: PathBuf,
    pub line: usize,
    pub call: &'static str,
}

impl fmt::Display for DirectWrite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (path, line) = (self.path.display(), self.line);
        if self.call == UNCLOSED {
            return write!(
                formatter,
                "{path}:{line}: this test module does not end on a `}}` line at its indent, so the check cannot tell where its test code ends"
            );
        }
        write!(
            formatter,
            "{path}:{line}: `{}` writes to the terminal directly; write through `logged` (`said`, `failed`, `counted`, or `window_line`)",
            self.call
        )
    }
}

/// Every direct write in the shell's source under `root`; an error when
/// that source is missing or holds no file to read.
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
    let at = |line: usize, call: &'static str| DirectWrite {
        path: path.to_path_buf(),
        line,
        call,
    };
    for (index, line) in text.lines().enumerate() {
        let code = line.split("//").next().unwrap_or_default();
        if tests.holds(line, code, index + 1) {
            continue;
        }
        found.extend(calls_in(code).map(|call| at(index + 1, call)));
    }
    found.extend(tests.unclosed().map(|line| at(line, UNCLOSED)));
    found
}

/// How far `code` opens braces, less how far it closes them.
fn depth_change(code: &str) -> isize {
    code.chars()
        .map(|character| match character {
            '{' => 1,
            '}' => -1,
            _ => 0,
        })
        .sum()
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

/// An inline test module being read.
struct Module {
    /// The line that must close it: its `mod` line's indent and `}`.
    closing: String,
    /// Its `mod` line, from 1.
    opened: usize,
    /// How deep in braces the reading is, the module's own counted.
    depth: isize,
}

/// Where an inline `#[cfg(test)]` module is, line by line. A module ends
/// where its braces balance; when that line is not its closing line, or
/// the file ends first, the module is a finding, as the check cannot tell
/// where its test code ends.
#[derive(Default)]
struct TestBlock {
    open: Option<Module>,
    /// The `mod` line of each module that did not end on its closing line.
    misplaced: Vec<usize>,
    /// The last line was `#[cfg(test)]`, or an attribute after it.
    is_after_cfg_test: bool,
}

impl TestBlock {
    /// Whether `line`, the file's line `number` whose code is `code`, is
    /// in a test module, or opens or closes one.
    fn holds(&mut self, line: &str, code: &str, number: usize) -> bool {
        if let Some(module) = &mut self.open {
            module.depth += depth_change(code);
            if module.depth <= 0 {
                if line != module.closing {
                    self.misplaced.push(module.opened);
                }
                self.open = None;
            }
            return true;
        }
        let trimmed = line.trim_start();
        let is_module = trimmed.starts_with("mod ") && trimmed.ends_with('{');
        if self.is_after_cfg_test && is_module {
            let indent = &line[..line.len() - trimmed.len()];
            let (closing, depth) = (format!("{indent}}}"), depth_change(code));
            self.open = Some(Module {
                closing,
                opened: number,
                depth,
            });
            self.is_after_cfg_test = false;
            return true;
        }
        let is_attribute = trimmed.starts_with("#[");
        self.is_after_cfg_test = trimmed == "#[cfg(test)]" || (self.is_after_cfg_test && is_attribute);
        false
    }

    /// The `mod` line of each module that did not end on its closing line,
    /// or never ended.
    fn unclosed(&self) -> impl Iterator<Item = usize> + '_ {
        let never = self.open.as_ref().map(|module| module.opened);
        self.misplaced.iter().copied().chain(never)
    }
}

/// The shell's source files, its tests and the `logged` module left out;
/// an error when there is no such folder or no file in it to read, as the
/// check would pass on nothing.
fn rust_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        let missing = format!("{} is not a folder", folder.display());
        return Err(io::Error::new(io::ErrorKind::NotFound, missing));
    }
    let mut files = Vec::new();
    collect(folder, folder, &mut files)?;
    if files.is_empty() {
        let empty = format!("{} holds no source file to read", folder.display());
        return Err(io::Error::new(io::ErrorKind::NotFound, empty));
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
