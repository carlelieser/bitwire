//! The parameter an RPC error is about (ARCHITECTURE §9.3, `data.field`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::category::CategoryField;
use crate::limit_rules::LimitField;
use crate::proxy::ProxyField;
use crate::request_rules::RequestField;
use crate::text_bounds::JobText;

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
    /// The setting `history.retention`.
    #[serde(rename = "history.retention")]
    HistoryRetention,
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
    /// `job.list`'s `idPrefix`: not 4 to 26 characters of a job id.
    #[serde(rename = "idPrefix")]
    IdPrefix,
    /// A job's link: an input of `job.add`, `job.previewNames`, or
    /// `job.checkDuplicates`, or the `input` of `job.probe` or
    /// `job.refreshSource`.
    #[serde(rename = "input")]
    Input,
    /// A `job.add` row's `key`: not 32 hex digits, given by an earlier
    /// row, or held by a job another row added.
    #[serde(rename = "key")]
    Key,
    /// A job's or a queue's folder.
    #[serde(rename = "directory")]
    Directory,
    /// The setting `storage.default_dir`: where a job with no folder of its
    /// own or its queue's goes.
    #[serde(rename = "storage.default_dir")]
    StorageDefaultDir,
    /// The host of a job's link: past 253 bytes no name lookup resolves it.
    #[serde(rename = "host")]
    Host,
    /// The setting `proxy.manual.host`: missing while `proxy.mode` is
    /// manual.
    #[serde(rename = "proxy.manual.host")]
    ProxyManualHost,
    /// The setting `proxy.manual.port`: missing while `proxy.mode` is
    /// manual, or on the blocked-port list.
    #[serde(rename = "proxy.manual.port")]
    ProxyManualPort,
    /// The setting `proxy.manual.user`: unset while `proxy.setPassword`
    /// needs it.
    #[serde(rename = "proxy.manual.user")]
    ProxyManualUser,
    /// `proxy.setPassword`'s `password`.
    #[serde(rename = "password")]
    Password,
}

impl From<ProxyField> for ErrorField {
    fn from(field: ProxyField) -> Self {
        match field {
            ProxyField::Host => Self::ProxyManualHost,
            ProxyField::Port => Self::ProxyManualPort,
        }
    }
}

impl ErrorField {
    /// The field a refused text of a job is, if a call can give it.
    pub fn of_text(text: JobText) -> Option<Self> {
        match text {
            JobText::Input => Some(Self::Input),
            JobText::Directory => Some(Self::Directory),
            JobText::Host => Some(Self::Host),
            JobText::ErrorMessage
            | JobText::Mime
            | JobText::DiskFullVolume
            | JobText::Origin
            | JobText::Name => None,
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
