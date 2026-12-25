use std::fmt;

use wasmtime::Trap;

use super::limiter::{LimitExceeded, LimitKind};
use crate::broker::Denial;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FaultKind {
    Trap,
    Timeout,
    OutOfFuel,
    MemoryLimit,
    TableLimit,
    /// Only for an import that has no error to return.
    CapabilityDenied(Denial),
    Instantiate,
    InitFailed,
    Discarded,
    CrashLoop,
    /// The call was not made, so the instance is kept.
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

    pub fn is_capability_denied(&self) -> bool {
        matches!(self.kind, FaultKind::CapabilityDenied(_))
    }

    /// `hit`, the limit the store's limiter saw, outranks the trap it caused.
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
