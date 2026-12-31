//! A report never holds the panic's message, which is free text that can
//! name a path, a link, or a file.

use std::panic::PanicHookInfo;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::frames::frames;
use crate::module::Places;
use crate::system;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Process {
    Engine,
    Desktop,
    Cli,
}

impl Process {
    pub fn name(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Desktop => "desktop",
            Self::Cli => "cli",
        }
    }
}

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    pub version: String,
    pub channel: Channel,
    pub os: String,
    pub os_version: Option<String>,
    pub arch: String,
    pub process: Process,
    /// `false` means not known to be fatal, never recovered from: the
    /// process may still end after it.
    pub fatal: bool,
    /// None outside Bitwire's source, whose paths name folders of the build
    /// machine.
    pub location: Option<Location>,
    pub backtrace: Vec<Frame>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub file: String,
    pub line: u32,
}

/// An unresolved frame names its module only when it is Bitwire's own or
/// the system's, never its folder; any other module is `other`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub symbol: Option<String>,
    pub module: Option<String>,
    pub offset: Option<u64>,
    /// The instruction address at panic time, kept only so a Windows
    /// frame can be resolved after the crash. Stripped on read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<u64>,
    /// The module's full path at panic time, kept only so a Windows
    /// frame can be resolved after the crash. Stripped on read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_path: Option<String>,
}

impl Report {
    /// Read when the hook is installed, so a panic reads no system file.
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

fn is_plain(name: &str) -> bool {
    !name.starts_with(['~', '.']) && !name.contains([':', '\\'])
}
