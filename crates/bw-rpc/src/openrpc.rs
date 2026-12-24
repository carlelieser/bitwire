//! The OpenRPC document for `api/bitwire-rpc.json` (ARCHITECTURE §9.2).

use bw_core::api::events::{
    EVENT_KINDS, JobEvent, JobRemovedEvent, JobStateEvent, JobUpdatedEvent, LimitsEvent, ProgressEvent,
    ResyncEvent,
};
use bw_core::api::plugin::PluginChangedEvent;
use bw_core::api::queue::QueueChangedEvent;
use bw_core::api::settings::SettingsChangedEvent;
use bw_core::api::{API_VERSION, RpcError};
use schemars::generate::SchemaSettings;
use schemars::{Schema, SchemaGenerator};
use serde_json::{Map, Value, json};

use crate::catalog::{self, Method};

/// Every method callable after `api.hello`, with shared types under
/// `components.schemas`. `x-error` is the shape of every refused call;
/// OpenRPC lists errors only as fixed code and message pairs.
pub fn document() -> Value {
    let mut settings = SchemaSettings::draft2020_12();
    settings.definitions_path = "/components/schemas".into();
    let mut generator = SchemaGenerator::new(settings);
    let methods: Vec<Value> = catalog::all()
        .map(|method| describe(method, &mut generator))
        .collect();
    let notifications = notifications(&mut generator);
    let error = generator.subschema_for::<RpcError>();
    let schemas: Map<String, Value> = generator.take_definitions(true);
    json!({
        "openrpc": "1.3.2",
        "info": { "title": "Bitwire engine API", "version": API_VERSION.to_string() },
        "methods": methods,
        "x-notifications": notifications,
        "x-error": error,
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

/// What `events.subscribe` pushes; OpenRPC has no place for server-sent
/// notifications, so they sit under an extension key.
fn notifications(generator: &mut SchemaGenerator) -> Vec<Value> {
    let schemas = [
        ("job.added", generator.subschema_for::<JobEvent>()),
        ("job.updated", generator.subschema_for::<JobUpdatedEvent>()),
        ("job.removed", generator.subschema_for::<JobRemovedEvent>()),
        ("job.state", generator.subschema_for::<JobStateEvent>()),
        ("job.progress", generator.subschema_for::<ProgressEvent>()),
        ("queue.changed", generator.subschema_for::<QueueChangedEvent>()),
        (
            "settings.changed",
            generator.subschema_for::<SettingsChangedEvent>(),
        ),
        ("engine.limits", generator.subschema_for::<LimitsEvent>()),
        ("plugin.changed", generator.subschema_for::<PluginChangedEvent>()),
        ("events.resync", generator.subschema_for::<ResyncEvent>()),
    ];
    debug_assert_eq!(schemas.len(), EVENT_KINDS.len());
    schemas
        .into_iter()
        .map(|(name, schema)| json!({ "name": name, "params": schema }))
        .collect()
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
