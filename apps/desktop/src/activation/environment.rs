//! Taking this start's activation token out of the process environment, the
//! crate's one change to the environment (ARCHITECTURE §10.1).

#![allow(
    unsafe_code,
    reason = "edition 2024 makes remove_var unsafe; it runs before any thread exists"
)]

use std::os::unix::ffi::OsStringExt as _;

use super::start::{Given, taken};

/// Reads this start's activation token and removes both variables, so
/// nothing started later (the engine, a browser, a viewer) inherits a spent
/// token. `DESKTOP_STARTUP_ID` is still set here: GTK copies it in a library
/// constructor before `main` but unsets it only when it opens its display.
///
/// # Safety
///
/// Call only while no other thread is alive in this process.
pub unsafe fn take_activation_token() -> Given {
    debug_assert_eq!(
        threads(),
        1,
        "the environment changes only while one thread is alive"
    );
    let taken = taken(|name| std::env::var_os(name).map(|value| value.into_vec()));
    for name in taken.to_remove {
        // SAFETY: the caller keeps every other thread from existing.
        unsafe { std::env::remove_var(name) };
    }
    taken.given
}

/// How many threads this process has now.
fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").map_or(0, Iterator::count)
}
