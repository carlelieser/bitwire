//! The Wasmtime sandbox plugins run in (PLUGINS §5): one engine, a
//! linker offering WASI and the `bitwire:plugin` imports, and a store per
//! instance with its own limits.

pub mod bindings;
mod call;
mod fault;
mod imports;
mod instance;
mod limiter;
mod state;
mod wasi;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine};

pub use fault::{Fault, FaultKind};
pub use imports::{MAX_KEY_BYTES, MAX_VALUE_BYTES};
pub use instance::{PluginSetup, ResolverInstance};
pub use state::HostPorts;
pub use wasi::OUTPUT_BYTES;

use bindings::ResolverPluginPre;
use state::HostState;

use crate::manifest::Manifest;
use crate::package::Package;

/// Fuel one call may burn, about a few seconds of CPU on a desktop core.
pub const DEFAULT_FUEL: u64 = 5_000_000_000;
/// Fuel between the guest's yields to the engine, so a call that never
/// returns still lets its timeout fire.
pub const DEFAULT_YIELD_INTERVAL: u64 = 100_000;

/// What every call of every plugin is held to on the host's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostConfig {
    pub fuel_per_call: u64,
    pub yield_interval: u64,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            fuel_per_call: DEFAULT_FUEL,
            yield_interval: DEFAULT_YIELD_INTERVAL,
        }
    }
}

/// A package the host cannot run.
#[derive(Debug)]
pub enum LoadError {
    /// The component does not compile for this engine.
    Compile(String),
    /// It imports something the host does not offer, or exports too little
    /// for its world.
    Link(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compile(message) => write!(formatter, "the plugin does not compile: {message}"),
            Self::Link(message) => write!(formatter, "the plugin does not link: {message}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// A component compiled and linked, ready to instantiate.
#[derive(Clone)]
pub struct Compiled {
    pre: ResolverPluginPre<HostState>,
    manifest: Arc<Manifest>,
}

impl Compiled {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
}

pub struct PluginHost {
    engine: Engine,
    linker: Linker<HostState>,
    config: HostConfig,
    ports: HostPorts,
}

impl PluginHost {
    pub fn new(config: HostConfig, ports: HostPorts) -> wasmtime::Result<Self> {
        let mut engine_config = Config::new();
        engine_config.consume_fuel(true);
        let engine = Engine::new(&engine_config)?;
        let linker = imports::linker(&engine)?;
        Ok(Self {
            engine,
            linker,
            config,
            ports,
        })
    }

    /// Compiles and links a package's component; slow, so callers run it
    /// off the async threads. The component must target the resolver world.
    pub fn compile(&self, package: &Package) -> Result<Compiled, LoadError> {
        let component = Component::new(&self.engine, &package.component)
            .map_err(|error| LoadError::Compile(format!("{error:#}")))?;
        let pre = self
            .linker
            .instantiate_pre(&component)
            .and_then(ResolverPluginPre::new)
            .map_err(|error| LoadError::Link(format!("{error:#}")))?;
        Ok(Compiled {
            pre,
            manifest: Arc::new(package.manifest.clone()),
        })
    }

    pub(crate) fn config(&self) -> HostConfig {
        self.config
    }

    pub(crate) fn ports(&self) -> &HostPorts {
        &self.ports
    }

    pub(crate) fn engine(&self) -> &Engine {
        &self.engine
    }
}

/// The timeout of a call: the manifest's `[limits] timeout`, or the
/// kind's default, capped at the kind's maximum (PLUGINS §3.2).
pub fn timeout(manifest: &Manifest, default: Duration, maximum: Duration) -> Duration {
    manifest.limits.timeout.unwrap_or(default).min(maximum)
}
