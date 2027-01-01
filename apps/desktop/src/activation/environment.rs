//! Taking this start's activation token out of the process environment, the
//! crate's one change to the environment (ARCHITECTURE §10.1).

#![allow(
    unsafe_code,
    reason = "edition 2024 makes remove_var unsafe; it runs before any thread exists"
)]

use std::os::unix::ffi::OsStringExt as _;

use super::start::{Given, Taken, taken};

/// Reads this start's activation token and removes both variables, so
/// nothing started later (the engine, a browser, a viewer) inherits a spent
/// token. The initial environment is read from `/proc/self/environ`, a
/// snapshot taken at exec, so a library constructor that unsets
/// `DESKTOP_STARTUP_ID` before `main` (GTK 3.24's `stash_startup_id` only
/// copies it, but other builds and other toolkits may not) cannot hide it.
/// If `/proc` is unreadable, the live environment is read instead.
/// `tests/start_environment.rs` holds this.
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
    let taken = match std::fs::read("/proc/self/environ") {
        Ok(bytes) => taken_from_initial(&bytes),
        Err(_) => taken(|name| std::env::var_os(name).map(|value| value.into_vec())),
    };
    for name in taken.to_remove {
        // SAFETY: the caller keeps every other thread from existing.
        unsafe { std::env::remove_var(name) };
    }
    taken.given
}

fn taken_from_initial(bytes: &[u8]) -> Taken {
    let mut values: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for entry in bytes.split(|byte| *byte == 0) {
        let Some((name, value)) = entry.split_once(|byte| *byte == b'=') else {
            continue;
        };
        values.push((name.to_vec(), value.to_vec()));
    }
    taken(|name| {
        values
            .iter()
            .find(|(candidate, _)| candidate == name.as_bytes())
            .map(|(_, value)| value.clone())
    })
}

fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").map_or(0, Iterator::count)
}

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

#[cfg(test)]
mod tests {
    use super::super::start::Given;
    use super::taken_from_initial;

    #[test]
    fn initial_environ_yields_desktop_startup_id() {
        let bytes = b"PATH=/usr/bin\x00DESKTOP_STARTUP_ID=x11-id_TIME1234\x00";
        assert_eq!(
            taken_from_initial(bytes).given,
            Given::Token("x11-id_TIME1234".to_owned())
        );
    }

    #[test]
    fn initial_environ_prefers_wayland_token() {
        let bytes = b"XDG_ACTIVATION_TOKEN=wayland-token\x00DESKTOP_STARTUP_ID=x11-id\x00";
        assert_eq!(
            taken_from_initial(bytes).given,
            Given::Token("wayland-token".to_owned())
        );
    }

    #[test]
    fn initial_environ_without_token_is_none() {
        assert_eq!(taken_from_initial(b"PATH=/usr/bin\x00").given, Given::None);
    }
}
