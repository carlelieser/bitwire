//! What a crash report holds, fixed by type (ARCHITECTURE §12.2): the
//! build, the system, the process, the panic's place in Bitwire's source,
//! and the stack as symbol names and offsets. Never the panic's message,
//! which is free text that can name a path, a link, or a file.

use std::ffi::c_void;
use std::panic::PanicHookInfo;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::{module, system};

/// The most frames a report holds; a deeper stack keeps its innermost.
const MAX_FRAMES: usize = 128;

/// Bitwire's version: one for every process of a build.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The process a report is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Process {
    Engine,
    Desktop,
    Cli,
}

impl Process {
    const ALL: [Self; 3] = [Self::Engine, Self::Desktop, Self::Cli];

    /// As a report and its file name write it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Desktop => "desktop",
            Self::Cli => "cli",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|process| process.name() == name)
    }
}

/// The releases a build is published on first: `beta` for a version with
/// a pre-release part, `stable` for a plain one (RELEASING, "Updates").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub fn of(version: &str) -> Self {
        let without_build = version.split('+').next().unwrap_or(version);
        if without_build.contains('-') {
            Self::Beta
        } else {
            Self::Stable
        }
    }
}

/// One crash report, as its file holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    pub version: String,
    pub channel: Channel,
    /// As Rust names it: `macos`, `windows`, `linux`, ...
    pub os: String,
    /// Such as `15.2`, `10.0.22631`, or `ubuntu 24.04`; none when the
    /// system does not say it in plain letters and digits.
    pub os_version: Option<String>,
    /// As Rust names it: `aarch64`, `x86_64`, ...
    pub arch: String,
    pub process: Process,
    /// Whether the panic is known to end the process: `true` on a path
    /// the process marks as its main one. `false` means not known to be
    /// fatal, never recovered from: a task's or a thread's panic, or one
    /// caught, after which the process may still end (ARCHITECTURE §12.2).
    pub fatal: bool,
    /// None when the panic is outside Bitwire's source, in a dependency or
    /// the standard library, whose paths name folders of the build machine.
    pub location: Option<Location>,
    pub backtrace: Vec<Frame>,
}

/// A place in Bitwire's source, its path relative to the repository.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub file: String,
    pub line: u32,
}

/// One frame of the stack. Resolved, it is its function's symbol,
/// demangled without its hash, and how far into the function the frame
/// is. Unresolved, as on Windows always (A-125), it is the file name of
/// the module it is in, never its folder, and how far into the module;
/// none of the three where the system does not say them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub symbol: Option<String>,
    pub module: Option<String>,
    pub offset: Option<u64>,
}

/// The process's one turn at reading symbols, given back when dropped.
/// While another holds it, a panic's report has unresolved frames, so two
/// panics at once never enter the system's symbol reader together (A-125).
#[must_use = "the turn lasts only while the value is kept"]
pub struct SymbolTurn(());

/// Whether symbols are read in a panic at all: not on Windows, where the
/// reader can fetch from a symbol server and is not safe on two threads.
const READS_SYMBOLS: bool = !cfg!(windows);

static IS_READING_SYMBOLS: AtomicBool = AtomicBool::new(false);

/// The process's turn at reading symbols; none while another holds it.
/// Code that reads symbols outside a panic takes it first.
pub fn symbol_turn() -> Option<SymbolTurn> {
    IS_READING_SYMBOLS
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
        .then_some(SymbolTurn(()))
}

impl Drop for SymbolTurn {
    fn drop(&mut self) {
        IS_READING_SYMBOLS.store(false, Ordering::Release);
    }
}

impl Report {
    /// This process's report with no panic in it yet; read when the hook is
    /// installed, so a panic reads no system file.
    pub(crate) fn of_process(process: Process) -> Self {
        Self {
            version: VERSION.to_owned(),
            channel: Channel::of(VERSION),
            os: std::env::consts::OS.to_owned(),
            os_version: system::os_version(),
            arch: std::env::consts::ARCH.to_owned(),
            process,
            fatal: true,
            location: None,
            backtrace: Vec::new(),
        }
    }

    /// The report of the panic `info` describes, without its message.
    pub(crate) fn of_panic(&self, info: &PanicHookInfo<'_>, fatal: bool) -> Self {
        let place = info.location();
        Self {
            fatal,
            location: place.and_then(|place| Location::in_source(place.file(), place.line())),
            backtrace: frames(),
            ..self.clone()
        }
    }
}

impl Location {
    /// `file`'s `line` when the file is in Bitwire's source: a relative
    /// path of plain names, as the build writes for workspace crates,
    /// written with `/` on every system. None for any other path: one from
    /// the root, a drive, or a home folder, or one that climbs out.
    pub fn in_source(file: &str, line: u32) -> Option<Self> {
        let mut names = Vec::new();
        for component in Path::new(file).components() {
            let Component::Normal(name) = component else {
                return None;
            };
            names.push(name.to_str().filter(|name| is_plain(name))?);
        }
        (!names.is_empty()).then(|| Self {
            file: names.join("/"),
            line,
        })
    }
}

/// A name a source path holds: not a home folder's `~`, not hidden, and
/// with no drive's `:` or a separator of another system in it.
fn is_plain(name: &str) -> bool {
    !name.starts_with(['~', '.']) && !name.contains([':', '\\'])
}

/// The current thread's stack, innermost first: resolved while this panic
/// has the turn at reading symbols, unresolved otherwise.
fn frames() -> Vec<Frame> {
    let turn = if READS_SYMBOLS { symbol_turn() } else { None };
    let mut frames = Vec::new();
    backtrace::trace(|frame| {
        if turn.is_some() {
            push_resolved(frame, &mut frames);
        } else {
            frames.push(Frame::unresolved(frame));
        }
        frames.len() < MAX_FRAMES
    });
    frames.truncate(MAX_FRAMES);
    frames
}

/// `frame`'s symbols, one for each function inlined into it.
fn push_resolved(frame: &backtrace::Frame, frames: &mut Vec<Frame>) {
    let mut is_resolved = false;
    backtrace::resolve_frame(frame, |symbol| {
        is_resolved = true;
        frames.push(Frame::of(frame.ip(), symbol));
    });
    if !is_resolved {
        frames.push(Frame::default());
    }
}

impl Frame {
    /// The name a frame's module is written with: the last name of the
    /// `path` it was loaded from, when that is plain ASCII letters, digits,
    /// dots, dashes and underscores; none for any other.
    pub fn module_name(path: &str) -> Option<String> {
        module::name_of(path)
    }

    fn of(ip: *mut c_void, symbol: &backtrace::Symbol) -> Self {
        Self {
            symbol: symbol.name().map(|name| format!("{name:#}")),
            module: None,
            offset: symbol.addr().and_then(|start| offset(ip, start)),
        }
    }

    fn unresolved(frame: &backtrace::Frame) -> Self {
        let base = frame.module_base_address();
        Self {
            symbol: None,
            module: base.and_then(module::file_name),
            offset: base.and_then(|base| offset(frame.ip(), base)),
        }
    }
}

/// How far `ip` is past `start`: an offset, never an address.
fn offset(ip: *mut c_void, start: *mut c_void) -> Option<u64> {
    let offset = ip.addr().checked_sub(start.addr())?;
    u64::try_from(offset).ok()
}
