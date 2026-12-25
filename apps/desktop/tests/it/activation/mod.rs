//! Bringing an open window to the front (FEATURES F-5.1 *Settings*), on
//! Tauri's mock runtime with a fake activator: a second start's activation
//! token reaches the window, without one the window asks for attention anew
//! each time until it is focused, a token raise not answered with focus asks
//! after 500 ms, and each attempt writes one `window.raise` line.

pub(crate) mod fakes;
mod hand_over;
mod heard;
mod line;
mod open_with;
mod open_with_bounds;
mod open_with_elsewhere;
mod open_with_empty;
mod open_with_lists;
mod open_with_not_unicode;
mod open_with_refused;
mod raise;
mod start;
