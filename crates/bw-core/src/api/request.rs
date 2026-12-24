//! Wire types of a job's request options (F-2.6), as `job.add` and
//! `job.probe` take them and `job.get` shows them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::locator::Locator;
use crate::path::ConflictPolicy;
use crate::request::{Credentials, Login, RequestContext, Secret};
use crate::response::ProbeResponse;

/// Cookies, headers, user agent, referrer, and credentials for a request.
/// They are stored encrypted; cookies, headers, and credentials go only to
/// the input's own origin (scheme, host, and port).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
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
    /// How to sign in when the server asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials: Option<CredentialsParams>,
}

/// How to sign in, sent only once the server asks and only to the input's
/// own origin. To an `http` input only with `allowUnencrypted`, as anyone
/// on the way could read them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "scheme",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CredentialsParams {
    /// Sent with HTTP Digest or Basic, as the server asks; Digest when it offers both.
    Password {
        /// Printable ASCII without a colon.
        user_name: Secret,
        password: Secret,
        #[serde(default)]
        allow_unencrypted: bool,
    },
    /// Sent as `Authorization: Bearer`.
    Bearer {
        /// `token68`: letters, digits, and `-._~+/`, then any `=` signs.
        token: Secret,
        #[serde(default)]
        allow_unencrypted: bool,
    },
}

impl From<&CredentialsParams> for Credentials {
    fn from(params: &CredentialsParams) -> Self {
        match params {
            CredentialsParams::Password {
                user_name,
                password,
                allow_unencrypted,
            } => Self {
                login: Login::Password {
                    user_name: user_name.clone(),
                    password: password.clone(),
                },
                can_send_unencrypted: *allow_unencrypted,
            },
            CredentialsParams::Bearer {
                token,
                allow_unencrypted,
            } => Self {
                login: Login::Bearer(token.clone()),
                can_send_unencrypted: *allow_unencrypted,
            },
        }
    }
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
    /// In a `job.add` entry, whether its job is a private download, in
    /// place of the shared `private`. Chosen at the add alone: no
    /// `job.update` changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
    /// Replaces the shared credentials, or `null` to sign in with none.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub credentials: Option<Option<CredentialsParams>>,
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
/// shows it. It has no field for a header or cookie value, nor for a user
/// name, password, or token, so no secret can reach it (ARCHITECTURE §12.2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    /// The method the job's requests use; absent for an input that is not
    /// fetched over HTTP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<RequestMethod>,
    /// The last probe's status and headers, with the value of every header
    /// that may be secret withheld; absent until the job is probed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_response: Option<ProbeResponse>,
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
    /// Absent when the job has no credentials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials: Option<CredentialsView>,
}

/// The HTTP method a job's requests use. A download only reads, so it is `GET`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum RequestMethod {
    #[serde(rename = "GET")]
    Get,
}

/// That the job has credentials, and of what kind, without them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CredentialsView {
    pub scheme: CredentialsScheme,
    /// Whether they may go to an `http` origin.
    pub allow_unencrypted: bool,
}

/// What a job's credentials are, as `scheme` names them in `credentials`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CredentialsScheme {
    Password,
    Bearer,
}

impl From<&Credentials> for CredentialsView {
    fn from(credentials: &Credentials) -> Self {
        let scheme = match credentials.login {
            Login::Password { .. } => CredentialsScheme::Password,
            Login::Bearer(_) => CredentialsScheme::Bearer,
        };
        Self {
            scheme,
            allow_unencrypted: credentials.can_send_unencrypted,
        }
    }
}

/// The job's cookies, without their values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CookiesView {
    /// How many `name=value` pairs the `Cookie` value holds.
    pub count: u32,
    /// The pairs' names, in order; a pair without a name is counted only.
    pub names: Vec<String>,
}

impl RequestView {
    /// What a job with link `input` sends with `context`, and the response
    /// it last got.
    pub fn of(input: &Locator, context: &RequestContext, last_response: Option<ProbeResponse>) -> Self {
        let is_http = matches!(input, Locator::Url(url) if matches!(url.scheme(), "http" | "https"));
        Self {
            method: is_http.then_some(RequestMethod::Get),
            last_response,
            ..Self::from(context)
        }
    }
}

impl From<&RequestContext> for RequestView {
    fn from(context: &RequestContext) -> Self {
        Self {
            method: None,
            last_response: None,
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
            credentials: context.credentials.as_ref().map(CredentialsView::from),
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
