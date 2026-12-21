use bw_core::filename::sanitize;

#[test]
fn only_the_last_path_component_is_kept() {
    assert_eq!(sanitize("../../.bashrc"), ".bashrc");
    assert_eq!(sanitize("..\\..\\evil.exe"), "evil.exe");
    assert_eq!(sanitize("/etc/passwd"), "passwd");
}

#[test]
fn dot_names_and_empty_names_become_the_fallback() {
    for suggested in ["", ".", "..", " . . ", "dir/"] {
        assert_eq!(sanitize(suggested), "download", "{suggested:?}");
    }
}

#[test]
fn control_characters_and_trailing_dots_and_spaces_are_removed() {
    assert_eq!(sanitize("re\u{7}port.pdf. "), "report.pdf");
    assert_eq!(sanitize("  notes.txt . . "), "notes.txt");
}

#[test]
fn bidi_overrides_cannot_disguise_an_extension() {
    assert_eq!(sanitize("invoice\u{202e}fdp.exe"), "invoicefdp.exe");
    assert_eq!(sanitize("a\u{2066}b\u{2069}.txt"), "ab.txt");
}

#[test]
fn windows_device_names_are_made_ordinary() {
    for suggested in ["CON", "nul.txt", "Com1", "LPT9.tar.gz", "aux .log"] {
        let cleaned = sanitize(suggested);
        assert_eq!(cleaned, format!("_{}", suggested.trim()), "{suggested:?}");
    }
    for suggested in ["CONSOLE", "COM0", "COM10", "LPT", "con.d/readme"] {
        assert_ne!(sanitize(suggested).chars().next(), Some('_'), "{suggested:?}");
    }
}

#[test]
fn names_are_nfc_normalized() {
    assert_eq!(sanitize("cafe\u{301}.txt"), "caf\u{e9}.txt");
}

#[test]
fn long_names_are_cut_to_255_bytes_on_a_character_boundary() {
    let cleaned = sanitize(&"é".repeat(200));

    assert_eq!(cleaned.len(), 254);
    assert_eq!(sanitize(&"a".repeat(300)).len(), 255);
}

#[test]
fn a_cut_never_leaves_a_trailing_dot() {
    assert_eq!(sanitize(&format!("{}.txt", "a".repeat(254))), "a".repeat(254));
}

#[test]
fn a_cut_that_leaves_only_dots_and_spaces_becomes_the_fallback() {
    assert_eq!(sanitize(&format!("{}x", ". ".repeat(200))), "download");
}

#[test]
fn unicode_spaces_exposed_by_trimming_dots_are_removed_too() {
    assert_eq!(sanitize("name\u{2002}. "), "name");
}

#[test]
fn sanitizing_twice_changes_nothing() {
    for suggested in [
        "CON.",
        "x\u{202e}.",
        &format!("{}.b", "a".repeat(254)),
        "e\u{301}\u{301}",
    ] {
        let once = sanitize(suggested);
        assert_eq!(sanitize(&once), once, "{suggested:?}");
    }
}
