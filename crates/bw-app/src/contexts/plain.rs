//! A request context as it is encrypted.

use bw_core::request::{CredentialRef, Referrer, RequestContext, Secret};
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
    credential: Option<String>,
    answers: Vec<(String, Secret)>,
    /// The origin the secrets are bound to; absent from rows sealed before
    /// contexts kept it, and for an input that is not a URL.
    origin: Option<String>,
}

impl From<&RequestContext> for Plain {
    fn from(context: &RequestContext) -> Self {
        Self {
            cookies: context.cookies.clone(),
            headers: context.headers.clone(),
            referrer: context.referrer.as_deref().map(ToString::to_string),
            user_agent: context.user_agent.clone(),
            credential: context.credential.as_ref().map(|reference| reference.0.clone()),
            answers: context.answers.clone(),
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

/// `context` as the JSON that is sealed, overwritten when dropped.
pub(super) fn to_json(context: &RequestContext) -> Zeroizing<Vec<u8>> {
    let mut json = Zeroizing::new(Vec::with_capacity(CAPACITY));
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
            credential: self.credential.map(CredentialRef),
            answers: self.answers,
            origin: origin.map(|url| url.origin()),
        })
    }
}
