use std::fmt;
use std::str::FromStr;

/// What an extension backs (PLUGINS §2). `protocol` and `verifier` are not
/// in `bitwire:plugin@1.0.0-rc.1` (PLUGINS §10), so they are not kinds yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExtensionKind {
    Resolver,
    RequestSigner,
    PostProcessor,
    Notifier,
    EventHandler,
    Scheduled,
    Ui,
}

impl ExtensionKind {
    pub const ALL: [Self; 7] = [
        Self::Resolver,
        Self::RequestSigner,
        Self::PostProcessor,
        Self::Notifier,
        Self::EventHandler,
        Self::Scheduled,
        Self::Ui,
    ];

    /// The manifest's `kind`, which is also the exported interface's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Resolver => "resolver",
            Self::RequestSigner => "request-signer",
            Self::PostProcessor => "post-processor",
            Self::Notifier => "notifier",
            Self::EventHandler => "event-handler",
            Self::Scheduled => "scheduled",
            Self::Ui => "ui",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

impl fmt::Display for ExtensionKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// The most bytes an extension name holds.
pub const MAX_EXTENSION_NAME_BYTES: usize = 32;

/// An extension's `name`: `[a-z0-9-]{1,32}`, `main` when the manifest gives
/// none. The host passes it to every call (PLUGINS §2, §3.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExtensionName(String);

impl ExtensionName {
    pub fn main() -> Self {
        Self("main".to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A string that is not an extension name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionNameError;

impl fmt::Display for ExtensionNameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an extension name is 1 to 32 of a-z, 0-9, and -")
    }
}

impl std::error::Error for ExtensionNameError {}

impl FromStr for ExtensionName {
    type Err = ExtensionNameError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let is_sized = !input.is_empty() && input.len() <= MAX_EXTENSION_NAME_BYTES;
        let is_charset = input
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if is_sized && is_charset {
            return Ok(Self(input.to_owned()));
        }
        Err(ExtensionNameError)
    }
}

impl fmt::Display for ExtensionName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
