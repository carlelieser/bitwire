//! Every method the server answers after `api.hello`, with the scope it
//! needs and the schemas the OpenRPC document is built from.

mod methods;
mod plugin_methods;

use bw_core::api::Scope;
use schemars::{JsonSchema, Schema, SchemaGenerator};

use methods::METHODS;
use plugin_methods::PLUGIN_METHODS;

type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

#[derive(Clone, Copy)]
pub struct Method {
    pub name: &'static str,
    pub summary: &'static str,
    pub scope: Scope,
    /// Also callable with the `capture` scope (ARCHITECTURE §9.1).
    pub is_capture: bool,
    /// `None` for methods without params.
    pub params: Option<SchemaFn>,
    pub result: SchemaFn,
}

fn inline<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.root_schema_for::<T>()
}

fn reference<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<T>()
}

const fn method(name: &'static str, summary: &'static str, scope: Scope) -> Method {
    Method {
        name,
        summary,
        scope,
        is_capture: false,
        params: None,
        result: reference::<()>,
    }
}

/// Every method, in the order the OpenRPC document lists them.
pub fn all() -> impl Iterator<Item = &'static Method> {
    METHODS.iter().chain(PLUGIN_METHODS.iter())
}

pub fn find(name: &str) -> Option<&'static Method> {
    all().find(|method| method.name == name)
}

/// Whether a connection granted `granted` may call `method`.
pub fn allows(granted: Scope, method: &Method) -> bool {
    match granted {
        Scope::Admin => true,
        Scope::Capture => method.is_capture,
        _ => granted >= method.scope,
    }
}
