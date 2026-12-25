pub mod bindings;
mod call;
mod engine;
mod epoch;
mod fault;
mod imports;
mod instance;
mod limiter;
mod state;
mod wasi;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use wasmtime::Engine;
use wasmtime::component::{Component, Linker};

pub use engine::MAX_WASM_STACK;
pub use epoch::{EPOCH_TICK, Epoch, EpochTicker, ThreadTicker};
pub use fault::{Fault, FaultKind};
pub use imports::{MAX_KEY_BYTES, MAX_VALUE_BYTES};
pub(crate) use instance::SHUTDOWN_TIMEOUT;
pub use instance::{PluginSetup, ResolverInstance};
pub use state::{FUEL_PER_HOST_CALL, HostPorts, MAX_IMPORT_ARGUMENT_BYTES, MAX_RESOURCES};
pub use wasi::{MAX_RANDOM_BYTES, OUTPUT_BYTES};

use bindings::ResolverPluginPre;
use epoch::Ticker;
use state::HostState;

use crate::manifest::Manifest;
use crate::package::Package;
use crate::package::code::CodeSize;

/// About a few seconds of CPU on a desktop core.
pub const DEFAULT_FUEL: u64 = 5_000_000_000;
/// Yields besides the epoch ones, so a guest busy on fuel shares its thread
/// fairly.
pub const DEFAULT_YIELD_INTERVAL: u64 = 100_000;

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

#[derive(Debug)]
pub enum LoadError {
    Compile(String),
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
    ticker: Ticker,
}

impl PluginHost {
    pub fn new(config: HostConfig, ports: HostPorts) -> wasmtime::Result<Self> {
        let engine = Engine::new(&engine::config())?;
        let linker = imports::linker(&engine)?;
        let ticker = Ticker::new(engine.clone(), Arc::clone(&ports.ticker));
        Ok(Self {
            engine,
            linker,
            config,
            ports,
            ticker,
        })
    }

    pub fn is_ticking(&self) -> bool {
        self.ticker.is_running()
    }

    /// Slow, so callers run it off the async threads. The code limits are
    /// checked here too, however the package was made.
    pub fn compile(&self, package: &Package) -> Result<Compiled, LoadError> {
        let size = CodeSize::of(&package.component).map_err(|error| LoadError::Compile(error.to_string()))?;
        size.check().map_err(|error| LoadError::Compile(error.reason))?;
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

    pub(crate) fn ticker(&self) -> &Ticker {
        &self.ticker
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        self.ticker.close();
    }
}

pub fn timeout(manifest: &Manifest, default: Duration, maximum: Duration) -> Duration {
    manifest.limits.timeout.unwrap_or(default).min(maximum)
}
