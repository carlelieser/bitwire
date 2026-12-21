use bitwire_desktop::clipboard::guard::{
    Copied, MAX_BYTES, Skip, admit_utf8, admit_utf16, is_kept_from_history, is_private,
};

#[test]
fn text_up_to_the_limit_is_let_out_and_longer_text_is_not() {
    assert_eq!(
        admit_utf8(vec![b'a'; MAX_BYTES]),
        Copied::Text("a".repeat(MAX_BYTES))
    );
    assert_eq!(
        admit_utf8(vec![b'a'; MAX_BYTES + 1]),
        Copied::Skipped(Skip::TooLong)
    );
}

#[test]
fn bytes_that_are_not_text_are_not_let_out() {
    assert_eq!(admit_utf8(vec![0xff, 0xfe]), Copied::Skipped(Skip::NoText));
}

#[test]
fn utf16_text_ends_at_the_first_nul_and_nothing_past_it_is_read() {
    let units: Vec<u16> = "ab\0cd".encode_utf16().collect();

    assert_eq!(admit_utf16(&units), Copied::Text("ab".to_owned()));
}

#[test]
fn utf16_text_with_no_nul_ends_with_the_units_given() {
    let units: Vec<u16> = "abc".encode_utf16().collect();

    assert_eq!(admit_utf16(&units), Copied::Text("abc".to_owned()));
}

#[test]
fn utf16_text_longer_than_the_limit_is_not_let_out() {
    assert_eq!(
        admit_utf16(&vec![u16::from(b'a'); MAX_BYTES + 1]),
        Copied::Skipped(Skip::TooLong)
    );
    // Few enough units, but more bytes once in UTF-8.
    let wide: Vec<u16> = "é".repeat(MAX_BYTES / 2 + 1).encode_utf16().collect();
    assert_eq!(admit_utf16(&wide), Copied::Skipped(Skip::TooLong));
}

#[test]
fn utf16_that_is_not_text_is_not_let_out() {
    assert_eq!(admit_utf16(&[0xd800]), Copied::Skipped(Skip::NoText));
}

#[test]
fn the_marks_of_a_password_manager_make_the_content_private_on_every_system() {
    let marks = [
        "org.nspasteboard.ConcealedType",
        "org.nspasteboard.TransientType",
        "x-kde-passwordManagerHint",
        "ExcludeClipboardContentFromMonitorProcessing",
    ];
    for mark in marks {
        assert!(is_private(["public.utf8-plain-text", mark]), "{mark}");
    }
    assert!(!is_private(["public.utf8-plain-text", "text/plain"]));
}

#[test]
fn content_kept_out_of_the_windows_clipboard_history_is_private() {
    assert!(is_kept_from_history(Some(0)));
    assert!(!is_kept_from_history(Some(1)));
    assert!(!is_kept_from_history(None));
}
