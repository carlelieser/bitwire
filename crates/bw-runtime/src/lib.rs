//! Async runtime glue: clocks, disk writer.

// An engine's stderr may be a pipe nobody reads; it says what it must through its warnings.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

mod clock;
mod events;

pub use clock::TokioClock;
pub use events::BroadcastEvents;
