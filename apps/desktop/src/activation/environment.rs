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
/// token. `DESKTOP_STARTUP_ID` is still set here: GTK 3.24 copies it in the
/// constructor `stash_startup_id` (gdk/gdk.c) before `main`, and unsets it
/// only in `gdk_get_desktop_startup_id`, which
/// `gdk_wayland_display_make_default` and `gdk_x11_display_make_default`
/// call when GTK opens its display. Built with constructors, GTK then keeps
/// the copy, and uses it when the window is focused or presented; a GTK
/// built without them is out of scope. GTK 3.24 never reads
/// `XDG_ACTIVATION_TOKEN`. `tests/start_environment.rs` holds this.
///
/// # Safety
///
/// Call only while no other thread is alive in this process.
pub unsafe fn take_activation_token() -> Given {
    debug_assert_eq!(
        threads(),
        1,
        "take_activation_token changes the environment, so it must run while this process has one thread; \
         found these: {}. Code or a library constructor that ran before it started them: move the take \
         before that code, or, if a constructor started them, report the names (ARCHITECTURE §10.1)",
        thread_names()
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

/// The names of this process's threads, for the assertion's message.
fn thread_names() -> String {
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return "unknown".to_owned();
    };
    let names: Vec<String> = tasks
        .filter_map(Result::ok)
        .map(|task| {
            std::fs::read_to_string(task.path().join("comm"))
                .map_or_else(|_| "?".to_owned(), |name| name.trim().to_owned())
        })
        .collect();
    names.join(", ")
}
