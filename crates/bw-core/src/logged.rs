//! The texts of a job's log entries, each within its bound and sent and
//! stored with whether it was cut, so an entry says so however it is read
//! back (ARCHITECTURE §9.2).

use std::ops::Deref;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::bounded::{Message, OriginText};

fn is_false(value: &bool) -> bool {
    !value
}

/// A logged reason, within its bound; sent and stored with whether it was
/// cut (`isCut`), so an entry says so however it is read back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "RawMessage", into = "RawMessage")]
pub struct LoggedMessage(pub Message);

impl LoggedMessage {
    pub fn cut(message: impl Into<String>) -> Self {
        Self(Message::cut(message))
    }
}

impl Deref for LoggedMessage {
    type Target = Message;

    fn deref(&self) -> &Message {
        &self.0
    }
}

impl PartialEq<str> for LoggedMessage {
    fn eq(&self, other: &str) -> bool {
        self.0 == *other
    }
}

#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
struct RawMessage {
    message: String,
    /// `message` was cut to its bound as it was stored.
    #[serde(default, skip_serializing_if = "is_false")]
    is_cut: bool,
}

impl From<RawMessage> for LoggedMessage {
    fn from(raw: RawMessage) -> Self {
        let mut message = Message::cut(raw.message);
        message.mark(raw.is_cut);
        Self(message)
    }
}

impl From<LoggedMessage> for RawMessage {
    fn from(logged: LoggedMessage) -> Self {
        let is_cut = logged.0.is_cut();
        Self {
            message: logged.0.into_string(),
            is_cut,
        }
    }
}

/// Where a redirect went, within an origin's bound; sent and stored with
/// whether it was cut (`isCut`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "RawOrigin", into = "RawOrigin")]
pub struct LoggedOrigin(pub OriginText);

impl LoggedOrigin {
    pub fn cut(origin: impl Into<String>) -> Self {
        Self(OriginText::cut(origin))
    }
}

impl Deref for LoggedOrigin {
    type Target = OriginText;

    fn deref(&self) -> &OriginText {
        &self.0
    }
}

#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
struct RawOrigin {
    to: String,
    /// `to` was cut to its bound as it was stored.
    #[serde(default, skip_serializing_if = "is_false")]
    is_cut: bool,
}

impl From<RawOrigin> for LoggedOrigin {
    fn from(raw: RawOrigin) -> Self {
        let mut to = OriginText::cut(raw.to);
        to.mark(raw.is_cut);
        Self(to)
    }
}

impl From<LoggedOrigin> for RawOrigin {
    fn from(logged: LoggedOrigin) -> Self {
        let is_cut = logged.0.is_cut();
        Self {
            to: logged.0.into_string(),
            is_cut,
        }
    }
}
