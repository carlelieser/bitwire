use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What went wrong, beyond the kind, for a client to word the failure
/// itself (FEATURES §5 "Engine errors").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureDetail {
    /// The host's name did not resolve to an address.
    UnresolvedHost,
    /// The server's certificate does not chain to a trusted root.
    UntrustedCertificate,
    /// The authority that issued the server's certificate withdrew it
    /// (P-164). No host in `tls.insecure_hosts` overrides this.
    RevokedCertificate,
    /// The system's verifier could not tell whether the server's
    /// certificate was withdrawn, and failed the check (P-164).
    RevocationUnknown,
    /// The credential store is locked, refused access, or missing; the job
    /// can run once it is available again.
    CredentialsUnavailable,
    /// The key that seals request contexts is missing or malformed, the
    /// store holds it in a form it cannot hand back, or the job's saved
    /// context does not open with it.
    CredentialsUnreadable,
    /// A file has the job's name, and the job's `skip` policy keeps it.
    ConflictSkip,
    /// A file has the job's name, and the job's `fail` policy keeps it.
    ConflictFail,
    /// A folder has the job's name, which no policy replaces.
    FolderInTheWay,
    /// A file or a link has the torrent's folder name, which no policy
    /// replaces.
    FileInTheWay,
    /// Every numbered name of the job's, up to `(9999)`, is taken in its
    /// folder.
    NamesExhausted,
    /// The server asked for a sign-in the job has no credentials for, or
    /// none of a kind it offered.
    SignInNeeded,
    /// The server asked for a sign-in the job's credentials may not go
    /// to: another origin than their link's, or `http` without
    /// `allowUnencrypted`. New ones would not be sent either.
    SignInNotSent,
    /// The server refused the job's credentials.
    SignInRejected,
    /// A proxy asked for a sign-in (`407`); proxies sign in with their own
    /// settings (F-2.5), never with the job's credentials.
    ProxySignInNeeded,
    /// The proxy could not be reached: refused, not found, or silent
    /// (F-2.5).
    ProxyUnreachable,
    /// Manual proxy mode has no host or port, so nothing that would use
    /// the proxy connects (F-2.5). Carries no host.
    ProxyNotSet,
    /// The proxy would not connect to the target, or answered with a
    /// header that is not its protocol's or is past its bound (F-2.5).
    ProxyRefused,
    /// With `tls`: TLS with an `https` proxy failed, not with the target
    /// (F-2.5).
    Proxy,
    /// A saved link names a file on another machine, which opening would
    /// send the person's sign-in to (#511).
    NetworkPath,
    /// A detail a newer engine sends that this version does not know.
    /// Never written, and no stored detail has its name.
    #[serde(other)]
    #[schemars(skip)]
    Unknown,
}

impl FailureDetail {
    pub const ALL: [Self; 20] = [
        Self::UnresolvedHost,
        Self::UntrustedCertificate,
        Self::RevokedCertificate,
        Self::RevocationUnknown,
        Self::CredentialsUnavailable,
        Self::CredentialsUnreadable,
        Self::ConflictSkip,
        Self::ConflictFail,
        Self::FolderInTheWay,
        Self::FileInTheWay,
        Self::NamesExhausted,
        Self::SignInNeeded,
        Self::SignInNotSent,
        Self::SignInRejected,
        Self::ProxySignInNeeded,
        Self::ProxyUnreachable,
        Self::ProxyNotSet,
        Self::ProxyRefused,
        Self::Proxy,
        Self::NetworkPath,
    ];

    /// The wire name used by the RPC API.
    pub fn name(self) -> &'static str {
        match self {
            Self::UnresolvedHost => "unresolved_host",
            Self::UntrustedCertificate => "untrusted_certificate",
            Self::RevokedCertificate => "revoked_certificate",
            Self::RevocationUnknown => "revocation_unknown",
            Self::CredentialsUnavailable => "credentials_unavailable",
            Self::CredentialsUnreadable => "credentials_unreadable",
            Self::ConflictSkip => "conflict_skip",
            Self::ConflictFail => "conflict_fail",
            Self::FolderInTheWay => "folder_in_the_way",
            Self::FileInTheWay => "file_in_the_way",
            Self::NamesExhausted => "names_exhausted",
            Self::SignInNeeded => "sign_in_needed",
            Self::SignInNotSent => "sign_in_not_sent",
            Self::SignInRejected => "sign_in_rejected",
            Self::ProxySignInNeeded => "proxy_sign_in_needed",
            Self::ProxyUnreachable => "proxy_unreachable",
            Self::ProxyNotSet => "proxy_not_set",
            Self::ProxyRefused => "proxy_refused",
            Self::Proxy => "proxy",
            Self::NetworkPath => "network_path",
            Self::Unknown => "unknown",
        }
    }

    /// The detail with this wire name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|detail| detail.name() == name)
    }
}
