//! Messages a test sends or reads that need no connection.

use serde_json::{Value, json};

/// A request view's options alone: the tests of options leave the method
/// and the last response to their own.
pub fn options_only(mut request: Value) -> Value {
    if let Some(fields) = request.as_object_mut() {
        fields.remove("method");
        fields.remove("lastResponse");
    }
    request
}

pub fn hello(token: &str, versions: &[u32]) -> Value {
    json!({ "token": token, "client": { "name": "test", "version": "0" }, "versions": versions })
}
