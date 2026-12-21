use bitwire_desktop::clipboard::selection::Asked;

const WINDOW: u32 = 0x0040_0001;
const TARGETS: u32 = 300;
const UTF8_STRING: u32 = 301;

#[test]
fn the_reply_for_the_format_asked_for_answers() {
    let asked = Asked {
        requestor: WINDOW,
        target: UTF8_STRING,
    };

    assert!(asked.is_answered_by(WINDOW, UTF8_STRING));
}

#[test]
fn a_late_reply_for_another_format_or_another_window_does_not() {
    let asked = Asked {
        requestor: WINDOW,
        target: UTF8_STRING,
    };

    assert!(!asked.is_answered_by(WINDOW, TARGETS));
    assert!(!asked.is_answered_by(WINDOW + 1, UTF8_STRING));
}
