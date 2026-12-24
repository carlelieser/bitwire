use std::fmt;

/// A capability a plugin may be granted (PLUGINS §4). Anything not granted
/// is denied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Capability {
    Network,
    Sockets,
    Credentials,
    Storage,
    FilesRead,
    FilesWrite,
    FilesFs,
    Exec,
    EngineJobs,
    Notify,
}

/// How much a capability risks, as the install review shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Capability {
    pub const ALL: [Self; 10] = [
        Self::Network,
        Self::Sockets,
        Self::Credentials,
        Self::Storage,
        Self::FilesRead,
        Self::FilesWrite,
        Self::FilesFs,
        Self::Exec,
        Self::EngineJobs,
        Self::Notify,
    ];

    /// The name the manifest, the RPC API, and the CLI use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Sockets => "sockets",
            Self::Credentials => "credentials",
            Self::Storage => "storage",
            Self::FilesRead => "files.read",
            Self::FilesWrite => "files.write",
            Self::FilesFs => "files.fs",
            Self::Exec => "exec",
            Self::EngineJobs => "engine.jobs",
            Self::Notify => "notify",
        }
    }

    /// What the capability lets a plugin do, in the words the desktop app
    /// titles it with (`apps/ui/src/plugins/settings/rows.ts`), lower case.
    pub fn action(self) -> &'static str {
        match self {
            Self::Network => "connect to the internet",
            Self::Sockets => "open network connections",
            Self::Credentials => "use saved credentials",
            Self::Storage => "keep its own data",
            Self::FilesRead => "read downloaded files",
            Self::FilesWrite => "change downloaded files",
            Self::FilesFs => "use folders you choose",
            Self::Exec => "run programs",
            Self::EngineJobs => "see and manage downloads",
            Self::Notify => "show notifications",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|capability| capability.name() == name)
    }

    /// The risk shown for the capability's narrowest scope; a wider scope,
    /// such as `network` to every host, can raise it (PLUGINS §4).
    pub fn risk(self) -> Risk {
        match self {
            Self::Storage | Self::FilesRead | Self::Notify => Risk::Low,
            Self::Network | Self::Credentials | Self::FilesWrite | Self::EngineJobs => Risk::Medium,
            Self::Sockets | Self::FilesFs | Self::Exec => Risk::High,
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
