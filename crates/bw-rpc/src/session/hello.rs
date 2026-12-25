//! `api.hello`: the token checked, the API version chosen, the scope granted.

use bw_core::api::{ErrorKind, HelloParams, HelloResult, Id, RpcError, Scope, select_version};
use serde_json::Value;

use super::Session;
use crate::{Outcome, catalog, parse, reply};

impl Session {
    pub(super) fn hello(&mut self, id: Option<&Id>, params: &Value) -> Outcome {
        if id.is_none() {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello must be a call, not a notification",
            ));
        }
        let params: HelloParams = parse(params.clone())?;
        if !same_secret(params.token.as_bytes(), self.config.token.as_bytes()) {
            return Err(RpcError::new(ErrorKind::Unauthorized, "invalid token"));
        }
        let version = select_version(&params.versions)
            .ok_or_else(|| RpcError::new(ErrorKind::VersionUnsupported, "no common API version"))?;
        let scope = Scope::Admin;
        self.scope = Some(scope);
        reply(&HelloResult {
            version,
            engine: self.config.engine_version.clone(),
            scope,
            methods: catalog::served(scope),
        })
    }
}

/// Compares without stopping at the first difference, so timing does not
/// reveal how much of a guessed token was right.
fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    let differences = given.iter().zip(expected).fold(0, |acc, (a, b)| acc | (a ^ b));
    given.len() == expected.len() && differences == 0
}
