//! `api.hello`: the token checked, the API version chosen, the scope granted.

use bw_core::api::{ErrorKind, HelloParams, HelloResult, Id, RpcError, Scope, select_version};
use serde_json::Value;

use super::Session;
use crate::{Outcome, ServerConfig, catalog, parse, reply};

/// The scopes a token may be granted, with no order among them, and the one
/// it gets when it asks for none (ARCHITECTURE §9.1).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Grants {
    allowed: &'static [Scope],
    default: Scope,
}

pub(super) const SESSION: Grants = Grants {
    allowed: &[Scope::Admin, Scope::Read, Scope::Capture],
    default: Scope::Admin,
};

pub(super) const CAPTURE: Grants = Grants {
    allowed: &[Scope::Capture],
    default: Scope::Capture,
};

impl Grants {
    /// The scope granted for `asked`: the default when absent, else `asked`
    /// if it is one of the set, else none.
    fn grant(&self, asked: Option<Scope>) -> Option<Scope> {
        let Some(asked) = asked else {
            return Some(self.default);
        };
        self.allowed.contains(&asked).then_some(asked)
    }
}

impl Session {
    pub(super) fn hello(&mut self, id: Option<&Id>, params: &Value) -> Outcome {
        if id.is_none() {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello must be a call, not a notification",
            ));
        }
        let params: HelloParams = parse(params.clone())?;
        let grants = grants_of(&self.config, &params.token)
            .ok_or_else(|| RpcError::new(ErrorKind::Unauthorized, "invalid token"))?;
        let scope = grants
            .grant(params.scope)
            .ok_or_else(|| RpcError::new(ErrorKind::Forbidden, "scope not allowed for this token"))?;
        let version = select_version(&params.versions)
            .ok_or_else(|| RpcError::new(ErrorKind::VersionUnsupported, "no common API version"))?;
        self.scope = Some(scope);
        reply(&HelloResult {
            version,
            engine: self.config.engine_version.clone(),
            scope,
            methods: catalog::served(scope),
        })
    }
}

/// What `given` may be granted. It is compared with both tokens in full each
/// time, so neither the answer nor its timing tells which one a wrong token
/// is nearer.
fn grants_of(config: &ServerConfig, given: &str) -> Option<&'static Grants> {
    let is_capture = same_secret(given.as_bytes(), config.capture_token.as_bytes());
    let is_session = same_secret(given.as_bytes(), config.token.as_bytes());
    matched(is_capture, is_session)
}

/// The capture token is matched first, so a token equal to both never
/// allows more than capture.
pub(super) fn matched(is_capture: bool, is_session: bool) -> Option<&'static Grants> {
    match (is_capture, is_session) {
        (true, _) => Some(&CAPTURE),
        (false, true) => Some(&SESSION),
        (false, false) => None,
    }
}

/// Compares without stopping at the first difference, so timing does not
/// reveal how much of a guessed token was right.
fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    let differences = given.iter().zip(expected).fold(0, |acc, (a, b)| acc | (a ^ b));
    given.len() == expected.len() && differences == 0
}
