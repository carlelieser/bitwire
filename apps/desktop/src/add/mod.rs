//! Where the add dialog opens (FEATURES §5 "Add dialog"): a sheet on the main
//! window while it is open, otherwise a window of its own.

mod place;
mod route;
pub mod window;

pub use place::{Display, centered, display_at};
pub use route::{Destination, MainWindow, Offer, Origin, Pending, Waiting, destination};
pub use window::open;

/// What the shell asks a window to do when text for the dialog is waiting.
const ADD_DOWNLOAD: &str = "add-download";
