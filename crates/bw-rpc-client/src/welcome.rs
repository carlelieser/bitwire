//! `api.hello`'s answer as an engine of any earlier build sends it: one
//! that lacks `methods` (added after #488's baseline) still welcomes.

use bw_core::api::{HelloResult, Scope};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Welcome {
    version: u32,
    engine: String,
    scope: Scope,
    #[serde(default)]
    methods: Vec<String>,
}

impl From<Welcome> for HelloResult {
    fn from(welcome: Welcome) -> Self {
        Self {
            version: welcome.version,
            engine: welcome.engine,
            scope: welcome.scope,
            methods: welcome.methods,
        }
    }
}
