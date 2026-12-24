//! What a crash report holds, fixed by type (ARCHITECTURE §12.2): the
//! build, the system, the process, the panic's place in Bitwire's source,
//! and the stack as symbol names and offsets. Never the panic's message,
//! which is free text that can name a path, a link, or a file.

use std::cell::Cell;
use std::ffi::c_void;
use std::panic::PanicHookInfo;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::module::{self, Places};
use crate::system;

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
    /// As a report writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Desktop => "desktop",
            Self::Cli => "cli",
        }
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
/// is. Unresolved, as on Windows always (A-125), it is the module it is in
/// and how far into the module: the module's file name when it is
/// Bitwire's own or the system's, never its folder, and `other` for any
/// other module; none of these where the system does not say them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub symbol: Option<String>,
    pub module: Option<String>,
    pub offset: Option<u64>,
}

thread_local! {
    /// Whether this thread is walking its stack, and so holds backtrace's
    /// lock: no module is named meanwhile.
    static IS_TRACING: Cell<bool> = const { Cell::new(false) };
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

    /// The report of the panic `info` describes, without its message; its
    /// frames' modules are named from `places`.
    pub(crate) fn of_panic(&self, info: &PanicHookInfo<'_>, fatal: bool, places: &Places) -> Self {
        let place = info.location();
        Self {
            fatal,
            location: place.and_then(|place| Location::in_source(place.file(), place.line())),
            backtrace: frames(places),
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
fn frames(places: &Places) -> Vec<Frame> {
    frames_with(|_, base| base, module::path_of, places)
}

/// [`frames`], with each unresolved frame's module base given by `base_of`
/// (from its address and the one the walk read) and each module's path by
/// `path_of`. The modules are named once the walk is over and has given
/// back backtrace's lock, once for each module (see [`module::path_of`]).
fn frames_with(
    base_of: impl Fn(usize, Option<usize>) -> Option<usize>,
    path_of: impl FnMut(usize) -> Option<String>,
    places: &Places,
) -> Vec<Frame> {
    let turn = if READS_SYMBOLS { symbol_turn() } else { None };
    let mut frames = Vec::new();
    let mut bases = Vec::new();
    IS_TRACING.set(true);
    backtrace::trace(|frame| {
        if turn.is_some() {
            push_resolved(frame, &mut frames);
            // A resolved frame has no module to name.
            bases.resize(frames.len(), None);
        } else {
            let ip = frame.ip().addr();
            let base = base_of(ip, frame.module_base_address().map(<*mut c_void>::addr));
            frames.push(Frame::unresolved(ip, base));
            bases.push(base);
        }
        frames.len() < MAX_FRAMES
    });
    IS_TRACING.set(false);
    drop(turn);
    frames.truncate(MAX_FRAMES);
    bases.truncate(MAX_FRAMES);
    name_modules(&mut frames, &bases, path_of, places);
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
    fn of(ip: *mut c_void, symbol: &backtrace::Symbol) -> Self {
        Self {
            symbol: symbol.name().map(|name| format!("{name:#}")),
            module: None,
            offset: symbol.addr().and_then(|start| offset(ip.addr(), start.addr())),
        }
    }

    /// The frame at `ip` in the module at `base`, its module named later.
    fn unresolved(ip: usize, base: Option<usize>) -> Self {
        Self {
            symbol: None,
            module: None,
            offset: base.and_then(|base| offset(ip, base)),
        }
    }
}

/// Names each frame's module from its base in `bases`, asking `path_of`
/// once for each module, however many frames are in it.
fn name_modules(
    frames: &mut [Frame],
    bases: &[Option<usize>],
    mut path_of: impl FnMut(usize) -> Option<String>,
    places: &Places,
) {
    let mut named: Vec<(usize, Option<String>)> = Vec::new();
    for (frame, base) in frames.iter_mut().zip(bases) {
        let Some(base) = *base else {
            continue;
        };
        frame.module = match named.iter().find(|(known, _)| *known == base) {
            Some((_, name)) => name.clone(),
            None => {
                let name = path_of(base).and_then(|path| places.name(&path));
                named.push((base, name.clone()));
                name
            }
        };
    }
}

/// How far `ip` is past `start`: an offset, never an address.
fn offset(ip: usize, start: usize) -> Option<u64> {
    u64::try_from(ip.checked_sub(start)?).ok()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{IS_TRACING, Places, frames_with, symbol_turn};

    const OWN: usize = 0x1000;
    const HOOK: usize = 0x2000;

    #[test]
    fn modules_are_named_once_each_after_the_stack_is_walked() {
        // Held, so the walk reads no symbol, as on Windows.
        let _turn = symbol_turn();
        let places = Places::at(r"C:\Bitwire", r"C:\Windows\System32");
        let walked = Cell::new(0_usize);
        // Every other frame in each of two modules.
        let base_of = |_, _| {
            walked.set(walked.get() + 1);
            Some(if walked.get().is_multiple_of(2) { OWN } else { HOOK })
        };
        let mut asked = Vec::new();
        let mut is_named_while_walking = false;
        let path_of = |base| {
            is_named_while_walking |= IS_TRACING.get();
            asked.push(base);
            let path = if base == OWN {
                r"C:\Bitwire\bitwired.exe"
            } else {
                r"C:\Tools\hook.dll"
            };
            Some(path.to_owned())
        };

        let frames = frames_with(base_of, path_of, &places);

        assert!(walked.get() >= 2, "{frames:?}");
        assert!(!is_named_while_walking, "a module named under backtrace's lock");
        asked.sort_unstable();
        assert_eq!(asked, [OWN, HOOK], "each module asked once");
        let modules: Vec<Option<&str>> = frames.iter().map(|frame| frame.module.as_deref()).collect();
        assert!(
            modules.contains(&Some("bitwired.exe")) && modules.contains(&Some("other")),
            "{modules:?}"
        );
        assert!(
            modules
                .iter()
                .all(|module| matches!(module, Some("bitwired.exe" | "other"))),
            "{modules:?}"
        );
    }
}
