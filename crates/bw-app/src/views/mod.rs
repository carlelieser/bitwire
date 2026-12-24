//! The job lists clients show, held by the engine (ADR-0013): each view's
//! ordered members, its selection and the selected jobs that no longer
//! match, with the versioned, positional changes that keep a client's rows
//! current. Pure state; reading the store and sending is the
//! caller's.

mod change;
mod key;
pub mod order;
mod selection;
mod sums;
mod view;

pub use change::{Emitted, MAX_OPS, Op};
pub use key::{LiveBy, LiveSort, Member, Reading, ViewQuery, ViewSort};
pub use selection::{
    Facts, IdCountError, MAX_IDS, MAX_PAGE, PageLimit, PageLimitError, SelectIds, SelectOp, SelectedPage,
    StaleCursor, Target, Totals, TotalsNews,
};
pub use view::{Moved, Seen, View};
