//! Why a call into a plugin failed on the host's side (PLUGINS §5
//! "Faults"). Every fault discards the instance; the job sees
//! `plugin_fault`, or `capability_denied` for a refused import.

use std::fmt;

use wasmtime::Trap;

use super::limiter::{LimitExceeded, LimitKind};
use crate::broker::Denial;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// The guest trapped: `unreachable`, a bad access, a panic.
    Trap,
    /// The call outran its timeout on the engine's clock.
    Timeout,
    /// The call used its fuel, the CPU budget of one call.
    OutOfFuel,
    /// The guest grew its memory past the plugin's limit.
    MemoryLimit,
    /// The guest grew a table past the host's limit.
    TableLimit,
    /// The guest called an import whose capability it lacks, where the
    /// import has no error to return.
    CapabilityDenied(Denial),
    /// The component does not instantiate: it imports something the host
    /// does not offer, or its start failed.
    Instantiate,
    /// `lifecycle.init` refused to start.
    InitFailed,
    /// An earlier fault discarded the instance.
    Discarded,
    /// The plugin faulted too often of late to be called (PLUGINS §5).
    CrashLoop,
    /// The host could not start the epoch ticker that guards a call, or
    /// the host has dropped, so the call was not made; the instance is
    /// kept.
    Unguarded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub kind: FaultKind,
    pub message: String,
}

impl Fault {
    pub fn new(kind: FaultKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// Whether the job should see `capability_denied` rather than `plugin_fault`.
    pub fn is_capability_denied(&self) -> bool {
        matches!(self.kind, FaultKind::CapabilityDenied(_))
    }

    /// The fault a failed call ended in. `hit` is the limit the store's
    /// limiter saw, which outranks the trap it caused.
    pub fn of_error(error: &wasmtime::Error, hit: Option<LimitKind>) -> Self {
        let kind = match (hit, error.downcast_ref::<LimitExceeded>()) {
            (Some(LimitKind::Memory), _) | (_, Some(LimitExceeded(LimitKind::Memory))) => {
                FaultKind::MemoryLimit
            }
            (Some(LimitKind::Table), _) | (_, Some(LimitExceeded(LimitKind::Table))) => FaultKind::TableLimit,
            _ => Self::kind_of(error),
        };
        Self::new(kind, format!("{error:#}"))
    }

    fn kind_of(error: &wasmtime::Error) -> FaultKind {
        if let Some(denial) = error.downcast_ref::<Denial>() {
            return FaultKind::CapabilityDenied(*denial);
        }
        match error.downcast_ref::<Trap>() {
            Some(Trap::OutOfFuel) => FaultKind::OutOfFuel,
            _ => FaultKind::Trap,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "plugin fault ({:?}): {}", self.kind, self.message)
    }
}

impl std::error::Error for Fault {}
