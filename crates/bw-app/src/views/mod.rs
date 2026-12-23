//! The job lists clients show, held by the engine (ADR-0013): each view's
//! ordered members, selection, and the selected jobs that no longer match,
//! with the versioned, positional changes that keep a client's rows
//! current. Pure state; reading the store and sending is the caller's.

mod change;
mod key;
pub mod order;
mod selection;
mod view;

pub use change::{Emitted, MAX_OPS, Op};
pub use key::{LiveBy, LiveSort, Member, ViewQuery, ViewSort};
pub use selection::{MAX_IDS, SelectError, SelectOp, Target, Totals};
pub use view::{Seen, View};
