//! `methods` defaults to empty: an older engine's `api.hello` omits it.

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
