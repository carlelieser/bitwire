//! What the system calls back into ends there, panic or not, so the system
//! is answered.

use bitwire_desktop::notify::unwind::contained;

/// Runs `body` as a completion handler does, then answers the system.
fn is_answered_after(body: impl FnOnce()) -> bool {
    contained("a callback", body);
    true
}

#[test]
fn a_callback_runs_whole_when_nothing_goes_wrong() {
    let mut has_run = false;

    assert!(is_answered_after(|| has_run = true));
    assert!(has_run);
}

#[test]
fn a_panic_in_a_callback_ends_there_and_the_system_is_answered() {
    assert!(is_answered_after(|| panic!("a callback that panics")));
}
