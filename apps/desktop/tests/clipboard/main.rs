//! The clipboard monitor's decisions (FEATURES F-1.2), apart from each
//! system's clipboard: which text counts as links, which links are offered
//! and how, what may leave the system code, and when the monitor reads.

#[path = "../stop/clock.rs"]
mod clock;

mod access;
mod busy;
mod changes;
mod fakes;
mod guard;
mod ledger;
mod links;
#[cfg(target_os = "macos")]
mod macos;
mod monitor;
mod selection;
mod setup;
mod watcher;
mod watching;
