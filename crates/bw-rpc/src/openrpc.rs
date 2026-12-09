//! The OpenRPC document for `api/bitwire-rpc.json` (ARCHITECTURE §9.2).

use bw_core::api::API_VERSION;
use schemars::generate::SchemaSettings;
use schemars::{Schema, SchemaGenerator};
use serde_json::{Map, Value, json};

use crate::catalog::{METHODS, Method};

/// Every method callable after `api.hello`, with shared types under
/// `components.schemas`.
pub fn document() -> Value {
    let mut settings = SchemaSettings::draft2020_12();
    settings.definitions_path = "/components/schemas".into();
    let mut generator = SchemaGenerator::new(settings);
    let methods: Vec<Value> = METHODS
        .iter()
        .map(|method| describe(method, &mut generator))
        .collect();
    let schemas: Map<String, Value> = generator.take_definitions(true);
    json!({
        "openrpc": "1.3.2",
        "info": { "title": "Bitwire engine API", "version": API_VERSION.to_string() },
        "methods": methods,
        "components": { "schemas": schemas },
    })
}

fn describe(method: &Method, generator: &mut SchemaGenerator) -> Value {
    let params = method
        .params
        .map_or_else(Vec::new, |params| by_name(params(generator)));
    json!({
        "name": method.name,
        "summary": method.summary,
        "paramStructure": "by-name",
        "params": params,
        "result": { "name": "result", "schema": (method.result)(generator) },
        "x-scope": method.scope,
    })
}

/// One content descriptor per property of a params object.
fn by_name(params: Schema) -> Vec<Value> {
    let required: Vec<Value> = params
        .get("required")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(properties) = params.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    properties
        .iter()
        .map(|(name, schema)| {
            let is_required = required.iter().any(|field| field == name);
            json!({ "name": name, "required": is_required, "schema": strip_meta(schema) })
        })
        .collect()
}

fn strip_meta(schema: &Value) -> Value {
    let mut schema = schema.clone();
    if let Some(object) = schema.as_object_mut() {
        object.remove("$schema");
    }
    schema
}
