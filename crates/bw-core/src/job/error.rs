use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Stable kinds a failed job reports in `error.kind` (ARCHITECTURE §9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobErrorKind {
    Network,
    HttpStatus,
    Tls,
    AuthRequired,
    LinkExpired,
    RemoteChanged,
    NoSource,
    ChecksumMismatch,
    Storage,
    SignatureInvalid,
    PostProcess,
    ArchivePassword,
    ArchiveIncomplete,
    ScanRejected,
    PluginFault,
    HostKeyUnknown,
    /// A file has the job's name and `storage.conflict` is `skip` or `fail`.
    FileExists,
    /// Bitwire itself failed: a bug, or damage to its own records, such as
    /// a job its core built that does not fit its torrent.
    Internal,
}

impl JobErrorKind {
    pub const ALL: [Self; 18] = [
        Self::Network,
        Self::HttpStatus,
        Self::Tls,
        Self::AuthRequired,
        Self::LinkExpired,
        Self::RemoteChanged,
        Self::NoSource,
        Self::ChecksumMismatch,
        Self::Storage,
        Self::SignatureInvalid,
        Self::PostProcess,
        Self::ArchivePassword,
        Self::ArchiveIncomplete,
        Self::ScanRejected,
        Self::PluginFault,
        Self::HostKeyUnknown,
        Self::FileExists,
        Self::Internal,
    ];

    /// The kind with this wire name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The wire name used by the RPC API.
    pub fn name(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::HttpStatus => "http_status",
            Self::Tls => "tls",
            Self::AuthRequired => "auth_required",
            Self::LinkExpired => "link_expired",
            Self::RemoteChanged => "remote_changed",
            Self::NoSource => "no_source",
            Self::ChecksumMismatch => "checksum_mismatch",
            Self::Storage => "storage",
            Self::SignatureInvalid => "signature_invalid",
            Self::PostProcess => "post_process",
            Self::ArchivePassword => "archive_password",
            Self::ArchiveIncomplete => "archive_incomplete",
            Self::ScanRejected => "scan_rejected",
            Self::PluginFault => "plugin_fault",
            Self::HostKeyUnknown => "host_key_unknown",
            Self::FileExists => "file_exists",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for JobErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
