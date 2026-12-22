//! The job state machine (ARCHITECTURE §5.1).
//!
//! [`transition`] is a pure function: it decides the next state and the
//! [`Effect`]s the application layer must carry out, and performs no I/O.

mod effect;
mod error;
mod event;
mod kind;
mod state;
mod transition;

pub use effect::Effect;
pub use error::JobErrorKind;
pub use event::{Event, ResumeScope};
pub use kind::JobState;
pub use state::{Failure, PauseReason, State, StepIndex};
pub use transition::{TransitionError, removal_effects, transition};
