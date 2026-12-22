//! A request context as it is encrypted.

use bw_core::request::{CredentialRef, RequestContext, Secret};
use serde::{Deserialize, Serialize};
use url::Url;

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
}

impl From<&RequestContext> for Plain {
    fn from(context: &RequestContext) -> Self {
        Self {
            cookies: context.cookies.clone(),
            headers: context.headers.clone(),
            referrer: context.referrer.as_ref().map(ToString::to_string),
            user_agent: context.user_agent.clone(),
            credential: context.credential.as_ref().map(|reference| reference.0.clone()),
            answers: context.answers.clone(),
        }
    }
}

impl Plain {
    pub(super) fn into_context(self) -> Option<RequestContext> {
        let referrer = self.referrer.as_deref().map(Url::parse).transpose().ok()?;
        Some(RequestContext {
            cookies: self.cookies,
            headers: self.headers,
            referrer,
            user_agent: self.user_agent,
            credential: self.credential.map(CredentialRef),
            answers: self.answers,
        })
    }
}
