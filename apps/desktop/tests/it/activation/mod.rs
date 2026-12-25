//! Bringing an open window to the front, on Tauri's mock runtime with a fake
//! activator; each attempt writes one `window.raise` line.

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
