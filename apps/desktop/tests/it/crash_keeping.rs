//! The shell's crash-report switch: the setting as last heard from the engine.

use bitwire_desktop::crash_reports::Keeping;

#[test]
fn the_setting_asked_for_at_the_start_is_followed_until_it_changes() {
    let keeping = Keeping::default();

    keeping.learned(true, keeping.changes());
    assert!(keeping.is_on());

    keeping.changed(false);
    assert!(!keeping.is_on());
}

#[test]
fn an_answer_that_comes_after_a_newer_change_is_left_out() {
    let keeping = Keeping::default();
    let asked_after = keeping.changes();

    keeping.changed(false);
    keeping.learned(true, asked_after);

    assert!(!keeping.is_on());
}
