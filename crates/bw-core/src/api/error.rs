use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::settings::SettingLocked;
use crate::category::CategoryField;
use crate::job::JobErrorKind;
use crate::limit_rules::{LimitField, LimitRule};
use crate::ports::{AuthChallenge, FailureDetail, StorageErrorKind};
use crate::request_rules::RequestField;
use crate::search::QueryLimit;
use crate::setting_rules::AllowedValues;
use crate::text_bounds::{JobText, TooLong};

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
}

impl ErrorKind {
    pub const ALL: [Self; 18] = [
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
    /// job's `downloadLimit`, or `data.allowed`: where in the params the
    /// refused value is, such as `inputs[1].options.headers[0].value`,
    /// `categories.user[2].name`, or a setting's key; never the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// `invalid_input`: the rule the refused speed limit broke.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<LimitRule>,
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
}

/// Why a call failed as `internal`, when a client can do better than say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InternalReason {
    /// The reply would pass the frame limit (`data.size`); a smaller page,
    /// or fewer ids, fits (ARCHITECTURE §9.2).
    ReplyTooLarge,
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

/// The parameter a refusal is about (`data.field`), by the name the caller
/// gave it. Each value is named on its own, so fields of other methods and
/// settings join the list as they are, whatever their spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ErrorField {
    /// `engine.setLimits`'s `download`.
    #[serde(rename = "download")]
    Download,
    /// A queue's `downloadLimit` in `queue.create` or `queue.update`, or a
    /// job's in `job.add` or `job.update`.
    #[serde(rename = "downloadLimit")]
    DownloadLimit,
    /// The setting `limits.download`.
    #[serde(rename = "limits.download")]
    LimitsDownload,
    /// The setting `limits.presets`.
    #[serde(rename = "limits.presets")]
    LimitsPresets,
    /// `job.add`'s `options.headers`.
    #[serde(rename = "headers")]
    Headers,
    /// `job.add`'s `options.cookies`.
    #[serde(rename = "cookies")]
    Cookies,
    /// `job.add`'s `options.userAgent`.
    #[serde(rename = "userAgent")]
    UserAgent,
    /// `job.add`'s `options.referrer`.
    #[serde(rename = "referrer")]
    Referrer,
    /// `job.add`'s and `job.update`'s `maxConnections`.
    #[serde(rename = "maxConnections")]
    MaxConnections,
    /// `job.add`'s and `job.update`'s `conflict`.
    #[serde(rename = "conflict")]
    Conflict,
    /// `job.add`'s, `job.update`'s, and `job.probe`'s `credentials`.
    #[serde(rename = "credentials")]
    Credentials,
    /// A plugin's answers a job holds, named by `job.refreshSource`'s
    /// refusal.
    #[serde(rename = "answers")]
    Answers,
    /// `job.list`'s `query`.
    #[serde(rename = "query")]
    Query,
    /// A job's `category` in `job.add`, `job.update`, or `job.list`.
    #[serde(rename = "category")]
    Category,
    /// The setting `categories.builtin`.
    #[serde(rename = "categories.builtin")]
    CategoriesBuiltin,
    /// The setting `categories.user`.
    #[serde(rename = "categories.user")]
    CategoriesUser,
    /// `job.list`'s `cursor`: malformed, or from a list in another order.
    #[serde(rename = "cursor")]
    Cursor,
    /// `job.list`'s `ids`: empty, past its bound, or not job ids.
    #[serde(rename = "ids")]
    Ids,
    /// A job's link: an input of `job.add`, `job.previewNames`, or
    /// `job.checkDuplicates`, or the `input` of `job.probe` or
    /// `job.refreshSource`.
    #[serde(rename = "input")]
    Input,
    /// A job's or a queue's folder.
    #[serde(rename = "directory")]
    Directory,
}

impl ErrorField {
    /// The field a refused text of a job is, if a call can give it.
    pub fn of_text(text: JobText) -> Option<Self> {
        match text {
            JobText::Input => Some(Self::Input),
            JobText::Directory => Some(Self::Directory),
            JobText::ErrorMessage | JobText::Mime | JobText::DiskFullVolume => None,
        }
    }
}

impl From<CategoryField> for ErrorField {
    fn from(field: CategoryField) -> Self {
        match field {
            CategoryField::Category => Self::Category,
            CategoryField::Builtin => Self::CategoriesBuiltin,
            CategoryField::User => Self::CategoriesUser,
        }
    }
}

impl From<RequestField> for ErrorField {
    fn from(field: RequestField) -> Self {
        match field {
            RequestField::Headers => Self::Headers,
            RequestField::Cookies => Self::Cookies,
            RequestField::UserAgent => Self::UserAgent,
            RequestField::Referrer => Self::Referrer,
            RequestField::MaxConnections => Self::MaxConnections,
            RequestField::Conflict => Self::Conflict,
            RequestField::Credentials => Self::Credentials,
            RequestField::Answers => Self::Answers,
        }
    }
}

impl From<LimitField> for ErrorField {
    fn from(field: LimitField) -> Self {
        match field {
            LimitField::Download => Self::Download,
            LimitField::DownloadLimit => Self::DownloadLimit,
            LimitField::LimitsDownload => Self::LimitsDownload,
            LimitField::LimitsPresets => Self::LimitsPresets,
        }
    }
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
