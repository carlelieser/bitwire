//! The stable kind of an error, as a client is told it and as a log line
//! names it.

use std::fmt;

use bw_core::api::ErrorKind;
use bw_core::ports::PluginRefusalKind;

use super::AppError;

/// An error as a log line names it (FEATURES F-7.3): its kind, and the
/// store's or disk's kind beneath it, never its text, which can name a
/// job's file or quote a stored value.
pub struct LoggedKind<'a>(&'a AppError);

impl AppError {
    pub fn logged(&self) -> LoggedKind<'_> {
        LoggedKind(self)
    }
}

impl fmt::Display for LoggedKind<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.kind().name())?;
        match self.0 {
            AppError::Storage(error) => write!(formatter, ": {}", error.kind.name()),
            AppError::State(error) => write!(formatter, ": {}", error.kind.name()),
            _ => Ok(()),
        }
    }
}

impl AppError {
    /// The stable kind a client is told (ARCHITECTURE §9.3).
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::UnknownJob(_) | Self::UnknownQueue(_) | Self::UnknownRemoval(_) => ErrorKind::NotFound,
            Self::Duplicate(_) => ErrorKind::Duplicate,
            Self::AddKey { .. } => ErrorKind::InvalidParams,
            Self::NotAllowed { .. } => ErrorKind::InvalidState,
            Self::InvalidInput(_)
            | Self::Folder(_)
            | Self::TooLong(_)
            | Self::FolderNotUnicode(_)
            | Self::PathTooLong { .. }
            | Self::InvalidConfigFile(_)
            | Self::InvalidPolicy(_)
            | Self::RequestOption(_)
            | Self::Category(_)
            | Self::Locked { .. }
            | Self::Limit(_)
            | Self::Retention(_)
            | Self::Setting(_)
            | Self::Proxy { .. }
            | Self::Password(_)
            | Self::Pair { .. }
            | Self::NameTaken(_)
            | Self::NamesExhausted(_)
            | Self::FolderClaimed { .. }
            | Self::Torrent(_)
            | Self::Adapter(_) => ErrorKind::InvalidInput,
            Self::Unsupported { .. } => ErrorKind::UnsupportedLocator,
            Self::Storage(_) | Self::Credentials(_) | Self::DataFolderFull { .. } => ErrorKind::Storage,
            Self::State(_) => ErrorKind::Internal,
            Self::Plugin(refusal) => Self::plugin_kind(refusal.kind),
            Self::Stopping => ErrorKind::Busy,
            Self::ConnectionsInUse(_) => ErrorKind::ConnectionsInUse,
            Self::HostBusy(_) => ErrorKind::HostBusy,
        }
    }

    /// The stable kind of a refused `plugin.*` call.
    pub fn plugin_kind(kind: PluginRefusalKind) -> ErrorKind {
        match kind {
            PluginRefusalKind::UnknownPlugin => ErrorKind::NotFound,
            PluginRefusalKind::AlreadyInstalled => ErrorKind::Duplicate,
            PluginRefusalKind::UnreadablePath => ErrorKind::InvalidInput,
            PluginRefusalKind::InvalidPackage
            | PluginRefusalKind::DigestMismatch
            | PluginRefusalKind::SideloadingOff
            | PluginRefusalKind::UnsupportedCapability
            | PluginRefusalKind::HostUnavailable => ErrorKind::Plugin,
            PluginRefusalKind::NotRequested => ErrorKind::CapabilityDenied,
            PluginRefusalKind::Store => ErrorKind::Internal,
        }
    }
}
