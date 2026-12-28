//! The relay protocol, as the extension speaks it (`apps/extension/src/host/
//! protocol.ts`): typed messages, never a raw RPC pass-through.

use serde::Deserialize;
use serde_json::{Value, json};

/// A host and an extension work only when theirs are equal.
pub const PROTOCOL_VERSION: u32 = 1;

/// The host refuses an inbound frame over 1 MiB.
pub const MAX_FRAME_BYTES: usize = 1_048_576;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub body: Body,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Body {
    Hello {
        protocol: u32,
    },
    Capture(CaptureBody),
    Probe(CaptureBody),
    ListRecent {
        #[serde(default)]
        limit: Option<u32>,
    },
    GetSettings,
    SetSiteRule {
        site: String,
        rule: SiteRule,
    },
    Open {
        route: OpenRoute,
        #[serde(default)]
        links: Option<Vec<String>>,
    },
}

/// One capture body: the inputs, the request options they carry, and the key
/// a resend repeats.
#[derive(Debug, Deserialize)]
pub struct CaptureBody {
    pub inputs: Vec<CaptureInput>,
    #[serde(default)]
    pub options: Option<CaptureOptions>,
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CaptureInput {
    pub input: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureOptions {
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub headers: Vec<RequestHeader>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub referrer: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RequestHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SiteRule {
    Always,
    Never,
    Default,
}

impl SiteRule {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Never => "never",
            Self::Default => "default",
        }
    }
}

/// `main`, `job/<id>`, or `add`, which carries the links for the add dialog.
#[derive(Debug, Deserialize)]
#[serde(try_from = "String")]
pub enum OpenRoute {
    Main,
    /// A job's route, `job/<id>`, forwarded to the app as it is.
    Job(String),
    Add,
}

impl TryFrom<String> for OpenRoute {
    type Error = String;

    fn try_from(route: String) -> Result<Self, Self::Error> {
        match route.as_str() {
            "main" => Ok(Self::Main),
            "add" => Ok(Self::Add),
            _ => route
                .strip_prefix("job/")
                .filter(|id| !id.is_empty() && !id.contains(['/', ' ']))
                .map(|id| Self::Job(id.to_owned()))
                .ok_or(route),
        }
    }
}

impl OpenRoute {
    /// The route the app is started with: `add` files its links under a new
    /// id, which the host names.
    pub fn with_intake(&self, intake: &str) -> String {
        match self {
            Self::Main => "main".to_owned(),
            Self::Job(id) => format!("job/{id}"),
            Self::Add => format!("add/{intake}"),
        }
    }
}

/// A refusal the extension names: `invalid` for a message the host refuses,
/// `unreachable` for a host that found no engine, `app_missing` for one the
/// host could not start; an engine error passes through by its own kind.
#[derive(Debug)]
pub enum HostError {
    Invalid(String),
    Unreachable(String),
    AppMissing(String),
    Engine {
        kind: String,
        message: String,
        data: Value,
    },
}

impl HostError {
    /// What the log names: the kind and the reason.
    pub fn summary(&self) -> String {
        match self {
            Self::Invalid(message) => format!("invalid: {message}"),
            Self::Unreachable(message) => format!("unreachable: {message}"),
            Self::AppMissing(message) => format!("app missing: {message}"),
            Self::Engine { kind, message, .. } => format!("{kind}: {message}"),
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Self::Invalid(message) => json!({ "kind": "invalid", "message": message }),
            Self::Unreachable(message) => json!({ "kind": "unreachable", "message": message }),
            Self::AppMissing(message) => json!({ "kind": "app_missing", "message": message }),
            Self::Engine { kind, message, data } => {
                let mut fields = data.as_object().cloned().unwrap_or_default();
                fields.insert("kind".to_owned(), json!(kind));
                fields.insert("message".to_owned(), json!(message));
                Value::Object(fields)
            }
        }
    }
}

/// `{ id, result }` or `{ id, error }`: a reply holds exactly one.
pub fn reply(id: u64, outcome: Result<Value, HostError>) -> Value {
    match outcome {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(error) => json!({ "id": id, "error": error.to_json() }),
    }
}
