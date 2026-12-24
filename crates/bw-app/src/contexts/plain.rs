//! A request context as it is encrypted.

use bw_core::plugin::{FieldPairs, PluginValues};
use bw_core::request::{Credentials, Login, Referrer, RequestContext, Secret};
use bw_core::request_rules;
use serde::{Deserialize, Serialize};
use url::Url;
use zeroize::Zeroizing;

/// Every field has a default, so a row sealed before a field was added
/// still opens.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Plain {
    cookies: Option<Secret>,
    headers: Vec<(String, Secret)>,
    referrer: Option<String>,
    user_agent: Option<String>,
    credentials: Option<PlainCredentials>,
    answers: Vec<(String, Secret)>,
    /// The add dialog's answers, by resolver.
    plugin_answers: Vec<(String, FieldPairs)>,
    /// Options the add sent for the job's steps, by step.
    step_options: Vec<(String, FieldPairs)>,
    /// The origin the secrets are bound to; absent for an input that is
    /// not a URL, and from rows an unreleased Bitwire sealed.
    origin: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlainCredentials {
    #[serde(flatten)]
    login: PlainLogin,
    can_send_unencrypted: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "scheme", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum PlainLogin {
    Password { user_name: Secret, password: Secret },
    Bearer { token: Secret },
}

impl From<&Credentials> for PlainCredentials {
    fn from(credentials: &Credentials) -> Self {
        let login = match &credentials.login {
            Login::Password { user_name, password } => PlainLogin::Password {
                user_name: user_name.clone(),
                password: password.clone(),
            },
            Login::Bearer(token) => PlainLogin::Bearer { token: token.clone() },
        };
        Self {
            login,
            can_send_unencrypted: credentials.can_send_unencrypted,
        }
    }
}

impl From<PlainCredentials> for Credentials {
    fn from(plain: PlainCredentials) -> Self {
        let login = match plain.login {
            PlainLogin::Password { user_name, password } => Login::Password { user_name, password },
            PlainLogin::Bearer { token } => Login::Bearer(token),
        };
        Self {
            login,
            can_send_unencrypted: plain.can_send_unencrypted,
        }
    }
}

impl From<&RequestContext> for Plain {
    fn from(context: &RequestContext) -> Self {
        Self {
            cookies: context.cookies.clone(),
            headers: context.headers.clone(),
            referrer: context.referrer.as_deref().map(ToString::to_string),
            user_agent: context.user_agent.clone(),
            credentials: context.credentials.as_ref().map(PlainCredentials::from),
            answers: context.answers.clone(),
            plugin_answers: context.plugin.answers.clone(),
            step_options: context.plugin.step_options.clone(),
            origin: context
                .origin
                .as_ref()
                .filter(|origin| origin.is_tuple())
                .map(url::Origin::ascii_serialization),
        }
    }
}

/// Room for the largest context `request_rules` lets through, escaped, so
/// the buffer is not grown, which would leave copies behind.
const CAPACITY: usize = 2 * request_rules::MAX_TOTAL_BYTES + 1024;

/// `context` as the JSON that is sealed, overwritten when dropped. Its
/// plugin values have their own bounds and any characters, so room for
/// each escaped as `\u0000` is added.
pub(super) fn to_json(context: &RequestContext) -> Zeroizing<Vec<u8>> {
    let capacity = CAPACITY + 6 * context.plugin.byte_len() + 1024;
    let mut json = Zeroizing::new(Vec::with_capacity(capacity));
    serde_json::to_writer(&mut *json, &Plain::from(context)).expect("a context serializes");
    json
}

impl Plain {
    pub(super) fn into_context(self) -> Option<RequestContext> {
        let referrer = self.referrer.as_deref().map(Url::parse).transpose().ok()?;
        let referrer = referrer.map(Referrer::new);
        let origin = self.origin.as_deref().map(Url::parse).transpose().ok()?;
        Some(RequestContext {
            cookies: self.cookies,
            headers: self.headers,
            referrer,
            user_agent: self.user_agent,
            credentials: self.credentials.map(Credentials::from),
            answers: self.answers,
            plugin: PluginValues {
                answers: self.plugin_answers,
                step_options: self.step_options,
            },
            origin: origin.map(|url| url.origin()),
        })
    }
}
