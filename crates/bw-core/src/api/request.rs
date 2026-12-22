//! Wire types of a job's request options (F-2.6), as `job.add` and
//! `job.probe` take them and `job.get` shows them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::path::ConflictPolicy;
use crate::request::{RequestContext, Secret};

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
    /// It can name a private page, so it is a secret like the cookies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<Secret>,
}

/// Request options, connection limit, download limit, and conflict
/// policy, each given one
/// in place of the one of the same name: in a `job.add` entry, the shared
/// one for that job alone. `null`, and for `headers` an empty list, leaves
/// the job none of it; a field left out keeps the shared one. Cookies,
/// headers, and the referrer go only to the entry's own origin.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptionsChange {
    /// 1 to 32 concurrent range requests, or `null` for `connections.per_job`.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub max_connections: Option<Option<u16>>,
    /// 1,000 to 100,000,000,000 bytes per second for this job alone, or
    /// `null` for none.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub download_limit: Option<Option<u64>>,
    /// Replaces the shared headers; an empty list sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Vec<RequestHeader>>,
    /// Replaces the shared `Cookie` value, or `null` to send none.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub cookies: Option<Option<Secret>>,
    /// Replaces the shared user agent, or `null` for Bitwire's own.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub user_agent: Option<Option<String>>,
    /// Replaces the shared referrer, or `null` to send none.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub referrer: Option<Option<Secret>>,
    /// What the job does when a file already has its name, in place of the
    /// shared policy; `overwrite` needs the job's name to be known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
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

/// What a job's requests carry, as `job.get` with `include: ["request"]`
/// shows it. It has no field for a header or cookie value, so no secret
/// can reach it (ARCHITECTURE §12.2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    /// Absent when Bitwire sends its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// The referrer's origin alone, such as `https://example.com`: its path
    /// and query can name a private page, so they stay sealed like the
    /// cookies. The origin is what every other site is sent anyway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer_origin: Option<String>,
    /// The extra headers' names, in order; a repeated name repeats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header_names: Vec<String>,
    /// Absent when the job sends no cookies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookies: Option<CookiesView>,
}

/// The job's cookies, without their values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CookiesView {
    /// How many `name=value` pairs the `Cookie` value holds.
    pub count: u32,
    /// The pairs' names, in order; a pair without a name is counted only.
    pub names: Vec<String>,
}

impl From<&RequestContext> for RequestView {
    fn from(context: &RequestContext) -> Self {
        Self {
            user_agent: context.user_agent.clone(),
            referrer_origin: context
                .referrer
                .as_deref()
                .map(|referrer| referrer.origin().ascii_serialization()),
            header_names: context.headers.iter().map(|(name, _)| name.clone()).collect(),
            cookies: context
                .cookies
                .as_ref()
                .map(|cookies| cookie_names(cookies.expose())),
        }
    }
}

/// The pairs of a `Cookie` value; a pair's name is what comes before `=`.
fn cookie_names(cookies: &str) -> CookiesView {
    let pairs: Vec<&str> = cookies
        .split(';')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .collect();
    let names = pairs
        .iter()
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, _)| name.trim())
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    CookiesView {
        count: u32::try_from(pairs.len()).unwrap_or(u32::MAX),
        names,
    }
}
