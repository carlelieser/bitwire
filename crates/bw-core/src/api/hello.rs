use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The API version this engine speaks by default.
pub const API_VERSION: u32 = 1;

/// Every API version this engine can speak, newest first.
pub const SUPPORTED_VERSIONS: &[u32] = &[API_VERSION];

/// The most names `api.hello` lists in `methods`.
pub const MAX_HELLO_METHODS: usize = 256;

/// What a connection may call (ARCHITECTURE §9.1). Scopes are not ordered:
/// a token carries the set of them it may be granted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Capture,
    Read,
    Control,
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Ignores fields it does not know, so a client of any version reaches negotiation.
#[schemars(extend("additionalProperties" = true))]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
}

/// `api.hello` parameters; the first call on every connection.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HelloParams {
    pub token: String,
    pub client: ClientInfo,
    /// API versions the client speaks.
    pub versions: Vec<u32>,
    /// The scope asked for. The engine grants it if it is one the token
    /// may be granted, and refuses the hello if not; when absent or `null`,
    /// the token's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
}

impl std::fmt::Debug for HelloParams {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HelloParams")
            .field("token", &"<redacted>")
            .field("client", &self.client)
            .field("versions", &self.versions)
            .field("scope", &self.scope)
            .finish()
    }
}

/// `api.hello` result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HelloResult {
    /// The selected API version.
    pub version: u32,
    /// The engine's own version.
    pub engine: String,
    pub scope: Scope,
    /// The sorted names of every method the engine serves on this
    /// connection's scope, taken from the router's own table; at most 256.
    #[schemars(length(max = 256))]
    pub methods: Vec<String>,
}

/// The newest version both sides speak.
pub fn select_version(client: &[u32]) -> Option<u32> {
    SUPPORTED_VERSIONS
        .iter()
        .copied()
        .find(|version| client.contains(version))
}
