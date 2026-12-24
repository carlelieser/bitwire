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
fn windows_device_names_are_made_ordinary() {
    let devices = [
        "CON",
        "nul.txt",
        "Com1",
        "LPT9.tar.gz",
        "aux .log",
        "COM0",
        "lpt0.bin",
        "COM\u{b9}",
        "lpt\u{b2}.txt",
        "COM\u{b3}",
        "CONIN$",
        "conout$.log",
    ];
    for suggested in devices {
        let cleaned = sanitize(suggested);
        assert_eq!(cleaned, format!("_{}", suggested.trim()), "{suggested:?}");
    }
    for suggested in [
        "CONSOLE",
        "COM10",
        "COM\u{b9}0",
        "COM\u{2074}",
        "LPT",
        "CONIN",
        "con.d/readme",
    ] {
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

#[test]
fn characters_that_draw_nothing_are_left_out() {
    assert_eq!(sanitize("re\u{200b}port\u{feff}.p\u{ad}df\u{2060}"), "report.pdf");
    assert_eq!(sanitize("a\u{200e}\u{200f}\u{2064}b"), "ab");
    assert_eq!(sanitize("\u{200d}\u{200c}"), "download");
}

#[test]
fn invisible_characters_are_left_out_before_the_other_rules() {
    assert_eq!(sanitize("NUL\u{200b}.txt"), "_NUL.txt");
    assert_eq!(sanitize("CON\u{202e}"), "_CON");
    assert_eq!(sanitize("cafe\u{200b}\u{301}.txt"), "caf\u{e9}.txt");
}

#[test]
fn a_name_shaped_like_a_windows_short_name_loses_its_tilde() {
    for (suggested, cleaned) in [
        ("REPORT~1.PDF", "REPORT_1.PDF"),
        ("progr~12", "progr_12"),
        ("A~1~2.txt", "A~1_2.txt"),
        ("abcdef~1.txt", "abcdef_1.txt"),
        ("r\u{e9}sum~1.txt", "r\u{e9}sum_1.txt"),
        ("R\u{c9}SUM~1.TXT", "R\u{c9}SUM_1.TXT"),
        ("REPORT~1.PDF ", "REPORT_1.PDF"),
    ] {
        assert_eq!(sanitize(suggested), cleaned, "{suggested:?}");
    }
    for suggested in [
        "a~b.txt",
        "longername~1.txt",
        "x~1.html",
        "~1.txt",
        "abcdefg~1.txt",
        "a~.txt",
    ] {
        assert_eq!(sanitize(suggested), suggested, "{suggested:?}");
    }
}

#[test]
fn a_joiner_is_judged_before_nfc_reorders_the_marks_beside_it() {
    assert_eq!(sanitize("\u{915}\u{94d}\u{93c}\u{200c}"), "\u{915}\u{93c}\u{94d}");
}
