//! Wire types of a job's request options (F-2.6), as `job.add` and
//! later methods take them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::request::Secret;

/// Cookies, headers, user agent, and referrer for a request. They are
/// stored encrypted; cookies and headers go only to the input's own origin
/// (scheme, host, and port).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RequestParams {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<String>,
}

/// One extra request header.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestHeader {
    /// A token, such as `Authorization`; not a header Bitwire sets itself,
    /// nor `Cookie`, `User-Agent`, or `Referer`, which have their own options.
    pub name: String,
    /// Printable ASCII.
    pub value: Secret,
}
