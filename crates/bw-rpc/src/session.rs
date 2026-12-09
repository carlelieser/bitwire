use std::sync::Arc;

use bw_core::api::{
    ErrorKind, HelloParams, HelloResult, Id, Request, Response, RpcError, Scope, select_version,
};
use serde_json::Value;

use crate::ServerConfig;

/// One connection's state: unauthenticated until `api.hello` succeeds.
pub struct Session {
    config: Arc<ServerConfig>,
    scope: Option<Scope>,
}

type Outcome = Result<Value, RpcError>;

impl Session {
    pub fn new(config: Arc<ServerConfig>) -> Self {
        Self { config, scope: None }
    }

    /// The response to one message; `None` for notifications.
    pub fn handle(&mut self, message: &[u8]) -> Option<Response> {
        let request: Request = match serde_json::from_slice(message) {
            Ok(request) => request,
            Err(error) => {
                return Some(Response::failure(
                    None,
                    RpcError::new(ErrorKind::ParseError, error.to_string()),
                ));
            }
        };
        let outcome = self.dispatch(&request);
        let id = request.id?;
        Some(match outcome {
            Ok(result) => Response::success(Some(id), result),
            Err(error) => Response::failure(Some(id), error),
        })
    }

    fn dispatch(&mut self, request: &Request) -> Outcome {
        if request.jsonrpc != "2.0" {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "jsonrpc must be \"2.0\"",
            ));
        }
        match (self.scope, request.method.as_str()) {
            (None, "api.hello") => self.hello(request.id.as_ref(), &request.params),
            (None, _) => Err(RpcError::new(
                ErrorKind::Unauthorized,
                "the first call must be api.hello",
            )),
            (Some(_), "api.hello") => Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello was already called",
            )),
            (Some(_), method) => Err(RpcError::new(
                ErrorKind::MethodNotFound,
                format!("unknown method {method}"),
            )),
        }
    }

    fn hello(&mut self, id: Option<&Id>, params: &Value) -> Outcome {
        if id.is_none() {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello must be a call, not a notification",
            ));
        }
        let params: HelloParams = serde_json::from_value(params.clone())
            .map_err(|error| RpcError::new(ErrorKind::InvalidParams, error.to_string()))?;
        if !same_secret(params.token.as_bytes(), self.config.token.as_bytes()) {
            return Err(RpcError::new(ErrorKind::Unauthorized, "invalid token"));
        }
        let version = select_version(&params.versions)
            .ok_or_else(|| RpcError::new(ErrorKind::VersionUnsupported, "no common API version"))?;
        self.scope = Some(Scope::Admin);
        let result = HelloResult {
            version,
            engine: self.config.engine_version.clone(),
            scope: Scope::Admin,
        };
        serde_json::to_value(result).map_err(|error| RpcError::new(ErrorKind::Internal, error.to_string()))
    }
}

/// Compares without stopping at the first difference, so timing does not
/// reveal how much of a guessed token was right.
fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    let differences = given.iter().zip(expected).fold(0, |acc, (a, b)| acc | (a ^ b));
    given.len() == expected.len() && differences == 0
}
