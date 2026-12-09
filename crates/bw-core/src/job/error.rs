use std::fmt;

/// Stable kinds a failed job reports in `error.kind` (ARCHITECTURE §9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
}

impl JobErrorKind {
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
        }
    }
}

impl fmt::Display for JobErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
