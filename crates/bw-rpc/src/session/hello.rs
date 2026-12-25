//! `api.hello`: the token checked, the API version chosen, the scope granted.

use bw_core::api::{ErrorKind, HelloParams, HelloResult, Id, RpcError, Scope, select_version};
use serde_json::Value;

use super::Session;
use crate::{Outcome, ServerConfig, catalog, parse, reply};

impl Session {
    pub(super) fn hello(&mut self, id: Option<&Id>, params: &Value) -> Outcome {
        if id.is_none() {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello must be a call, not a notification",
            ));
        }
        let params: HelloParams = parse(params.clone())?;
        let allowed = allowed_by(&self.config, &params.token)
            .ok_or_else(|| RpcError::new(ErrorKind::Unauthorized, "invalid token"))?;
        let version = select_version(&params.versions)
            .ok_or_else(|| RpcError::new(ErrorKind::VersionUnsupported, "no common API version"))?;
        let scope = params.scope.map_or(allowed, |asked| asked.min(allowed));
        self.scope = Some(scope);
        reply(&HelloResult {
            version,
            engine: self.config.engine_version.clone(),
            scope,
            methods: catalog::served(scope),
        })
    }
}

/// The most `given` allows. It is compared with both tokens in full each
/// time, so neither the answer nor its timing tells which one a wrong token
/// is nearer; the capture token is matched first, so it never allows more.
fn allowed_by(config: &ServerConfig, given: &str) -> Option<Scope> {
    let is_capture = same_secret(given.as_bytes(), config.capture_token.as_bytes());
    let is_session = same_secret(given.as_bytes(), config.token.as_bytes());
    match (is_capture, is_session) {
        (true, _) => Some(Scope::Capture),
        (false, true) => Some(Scope::Admin),
        (false, false) => None,
    }
}

/// Compares without stopping at the first difference, so timing does not
/// reveal how much of a guessed token was right.
fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    let differences = given.iter().zip(expected).fold(0, |acc, (a, b)| acc | (a ^ b));
    given.len() == expected.len() && differences == 0
}
