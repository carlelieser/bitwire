use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::error_field::ErrorField;
use crate::api::settings::SettingLocked;
use crate::folder_rule::FolderRule;
use crate::job::JobErrorKind;
use crate::limit_rules::LimitRule;
use crate::locator::LocatorRule;
use crate::ports::{AuthChallenge, FailureDetail, StorageErrorKind};
use crate::retention::RetentionRule;
use crate::search::QueryLimit;
use crate::setting_rules::AllowedValues;
use crate::text_bounds::TooLong;

/// Error codes (ARCHITECTURE §9.3): JSON-RPC's reserved codes plus
/// Bitwire's stable ones; `data.kind` repeats [`ErrorKind::name`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    ParseError,
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    Internal,
    Unauthorized,
    Forbidden,
    VersionUnsupported,
    NotFound,
    InvalidState,
    Duplicate,
    InvalidInput,
    UnsupportedLocator,
    Storage,
    Plugin,
    CapabilityDenied,
    Busy,
    Superseded,
    ConnectionsInUse,
    HostBusy,
}

impl ErrorKind {
    pub const ALL: [Self; 20] = [
        Self::ParseError,
        Self::InvalidRequest,
        Self::MethodNotFound,
        Self::InvalidParams,
        Self::Internal,
        Self::Unauthorized,
        Self::Forbidden,
        Self::VersionUnsupported,
        Self::NotFound,
        Self::InvalidState,
        Self::Duplicate,
        Self::InvalidInput,
        Self::UnsupportedLocator,
        Self::Storage,
        Self::Plugin,
        Self::CapabilityDenied,
        Self::Busy,
        Self::Superseded,
        Self::ConnectionsInUse,
        Self::HostBusy,
    ];

    pub fn code(self) -> i64 {
        self.code_and_name().0
    }

    pub fn name(self) -> &'static str {
        self.code_and_name().1
    }

    pub fn from_code(code: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    fn code_and_name(self) -> (i64, &'static str) {
        match self {
            Self::ParseError => (-32700, "parse_error"),
            Self::InvalidRequest => (-32600, "invalid_request"),
            Self::MethodNotFound => (-32601, "method_not_found"),
            Self::InvalidParams => (-32602, "invalid_params"),
            Self::Internal => (-32603, "internal"),
            Self::Unauthorized => (1001, "unauthorized"),
            Self::Forbidden => (1002, "forbidden"),
            Self::VersionUnsupported => (1003, "version_unsupported"),
            Self::NotFound => (1101, "not_found"),
            Self::InvalidState => (1102, "invalid_state"),
            Self::Duplicate => (1103, "duplicate"),
            Self::InvalidInput => (1104, "invalid_input"),
            Self::UnsupportedLocator => (1201, "unsupported_locator"),
            Self::Storage => (1301, "storage"),
            Self::Plugin => (1401, "plugin"),
            Self::CapabilityDenied => (1402, "capability_denied"),
            Self::Busy => (1501, "busy"),
            Self::Superseded => (1502, "superseded"),
            Self::ConnectionsInUse => (1503, "connections_in_use"),
            Self::HostBusy => (1504, "host_busy"),
        }
    }
}

/// What an RPC error's `data` carries (ARCHITECTURE §9.3), so a client can
/// tell refusals apart without reading the message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ErrorData {
    /// Repeats the code's name.
    pub kind: ErrorKind,
    /// `duplicate`: the job that already has the input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    /// A probe that reached the source and failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorCause>,
    /// `invalid_input`: a file of this name is already in the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_name: Option<String>,
    /// `storage`: what went wrong on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<StorageErrorKind>,
    /// `invalid_input` and `invalid_params`: the parameter that was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<ErrorField>,
    /// `invalid_input` with a request option's or a category's `field`, a
    /// job's `downloadLimit`, or `data.allowed`, and `invalid_params` with
    /// `field` `key`: where in the params the refused value is, such as
    /// `inputs[1].options.headers[0].value`, `categories.user[2].name`,
    /// `inputs[3].key`, or a setting's key; never the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// `invalid_input`: the rule the refused speed limit,
    /// `history.retention`, or folder broke.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<RefusedRule>,
    /// `invalid_params`: the limit a refused `job.list` query went past.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_limit: Option<QueryLimit>,
    /// `invalid_input`: the setting a layer above the stored ones fixes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<SettingLocked>,
    /// `invalid_input` of a setting other than a speed limit or a
    /// category: what the setting `data.path` names allows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed: Option<AllowedValues>,
    /// `invalid_params`: the most rows one `job.add`, `job.previewNames`,
    /// or `job.checkDuplicates` takes, when `inputs` held more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rows: Option<u64>,
    /// `invalid_input` of a link or folder longer than a job's may be
    /// (ARCHITECTURE §9.2), and `internal` of a reply too large for a
    /// message: how long it was, and the most it may be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<SizeExceeded>,
    /// `internal`: what went wrong, when a client can act on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<InternalReason>,
    /// `connections_in_use`: the connection limit still full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<ConnectionLimit>,
    /// `host_busy`: when the host's quiet period ends, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<i64>,
    /// `plugin`, `capability_denied`, `not_found`, and `duplicate` of a
    /// `plugin.*` call: the plugin it concerns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    /// `capability_denied`: the capability, by its manifest name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<crate::api::plugin::CapabilityName>,
    /// `invalid_input`: which refusal it is, where the code alone does not
    /// say; front ends match it and word it themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<RefusalDetail>,
    /// `invalid_input` with `detail` `torrents_unavailable`: the index of
    /// every magnet or `.torrent` input in the call, rising.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<u64>>,
    /// `invalid_input` of a write that leaves two settings checked
    /// together disagreeing: the other one, and where its value comes from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<crate::api::settings::PairRefusal>,
}

/// Which `invalid_input` refusal it is, beyond the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefusalDetail {
    /// `job.add` held a magnet link or a `.torrent` file while torrents are
    /// switched off in this build (FEATURES F-2.10).
    TorrentsUnavailable,
    /// The folder `data.field` names is not valid Unicode, so no text of
    /// it names the same folder (#598).
    FolderNotUnicode,
}

/// Why a call failed as `internal`, when a client can do better than say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InternalReason {
    /// The reply would pass the frame limit (`data.size`); a smaller page,
    /// or fewer ids, fits (ARCHITECTURE §9.2).
    ReplyTooLarge,
}

/// A connection limit (FEATURES F-2.1): the host's, or the global one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionLimit {
    Host,
    Global,
}

/// How many bytes a refused value held, and the most it may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SizeExceeded {
    pub bytes: u64,
    pub max_bytes: u64,
}

impl From<TooLong> for SizeExceeded {
    fn from(refusal: TooLong) -> Self {
        Self {
            bytes: wire_bytes(refusal.bytes),
            max_bytes: wire_bytes(refusal.max_bytes()),
        }
    }
}

fn wire_bytes(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

impl ErrorData {
    pub fn of(kind: ErrorKind) -> Self {
        Self {
            kind,
            job_id: None,
            error: None,
            taken_name: None,
            storage: None,
            field: None,
            path: None,
            rule: None,
            query_limit: None,
            locked: None,
            allowed: None,
            max_rows: None,
            size: None,
            reason: None,
            limit: None,
            retry_at: None,
            plugin_id: None,
            capability: None,
            detail: None,
            inputs: None,
            pair: None,
        }
    }
}

/// Why a probe failed, as a failed job would say it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorCause {
    /// The kind a failed job would report (ARCHITECTURE §9.3).
    pub kind: JobErrorKind,
    /// The HTTP status the server answered with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// What went wrong beyond the kind, when the adapter could tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<FailureDetail>,
    /// How the server asked for a sign-in, for `auth_required`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub challenge: Option<AuthChallenge>,
}

/// The rule a refused value broke (`data.rule`), told apart by its `name`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RefusedRule {
    Limit(LimitRule),
    Retention(RetentionRule),
    Locator(LocatorRule),
    Folder(FolderRule),
}

impl From<FolderRule> for RefusedRule {
    fn from(rule: FolderRule) -> Self {
        Self::Folder(rule)
    }
}

impl From<LimitRule> for RefusedRule {
    fn from(rule: LimitRule) -> Self {
        Self::Limit(rule)
    }
}

impl From<LocatorRule> for RefusedRule {
    fn from(rule: LocatorRule) -> Self {
        Self::Locator(rule)
    }
}

impl From<RetentionRule> for RefusedRule {
    fn from(rule: RetentionRule) -> Self {
        Self::Retention(rule)
    }
}
