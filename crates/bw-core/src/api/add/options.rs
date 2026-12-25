//! The options every input of one `job.add` shares.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::AddStart;
use crate::api::plugin_values::ExtensionValues;
use crate::api::request::{CredentialsParams, RequestHeader, RequestParams};
use crate::path::ConflictPolicy;
use crate::request::Secret;

/// Options shared by every input of one `job.add`. The request options are
/// stored encrypted; no result reports a header or cookie value. Cookies
/// and headers go only to each input's own origin (scheme, host, and port).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddOptions {
    /// How every job of the call begins; `queued` when absent.
    #[serde(default, skip_serializing_if = "AddStart::is_queued")]
    pub start: AddStart,
    /// Absolute folder for the files; defaults to the queue's, then the
    /// category's while `storage.sort_by_category` is on, then
    /// `storage.default_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// Queue id; defaults to the default queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// What each job does when a file already has its name, in place of
    /// `storage.conflict`; `overwrite` needs the entry's own `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    /// A category's id, set by hand, so the name and media type no longer
    /// change it; absent takes the one they give.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Concurrent range requests for each job, 1 to 32, in place of
    /// `connections.per_job`; the per-host and total caps still apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_connections: Option<u16>,
    /// Bytes per second each job downloads at most, 1,000 to
    /// 100,000,000,000, under its queue's and the engine's limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<u64>,
    /// Each job is a private download (FEATURES F-7.3); `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Extra request headers, in order; a name may repeat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<RequestHeader>,
    /// The `Cookie` header's value, such as `session=abc; theme=dark`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookies: Option<Secret>,
    /// Replaces Bitwire's own `User-Agent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// An `http` or `https` URL sent as `Referer`, without its fragment.
    /// It can name a private page, so it is a secret like the cookies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<Secret>,
    /// How each job signs in when its server asks; only when every input
    /// that takes them shares one origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials: Option<CredentialsParams>,
    /// Options for the call's `batch` steps, by step (PLUGINS §5.3): one
    /// set for the batch, kept sealed by every job of the call.
    #[serde(default, skip_serializing_if = "ExtensionValues::is_empty")]
    pub step_options: ExtensionValues,
}

impl AddOptions {
    /// The request options alone.
    pub fn request(&self) -> RequestParams {
        RequestParams {
            headers: self.headers.clone(),
            cookies: self.cookies.clone(),
            user_agent: self.user_agent.clone(),
            referrer: self.referrer.clone(),
            credentials: self.credentials.clone(),
        }
    }
}
