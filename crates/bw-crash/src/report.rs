//! What a crash report holds, fixed by type (ARCHITECTURE §12.2): the
//! build, the system, the process, the panic's place in Bitwire's source,
//! and the stack as symbol names and offsets. Never the panic's message,
//! which is free text that can name a path, a link, or a file.

use std::panic::PanicHookInfo;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::frames::frames;
use crate::module::Places;
use crate::system;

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
