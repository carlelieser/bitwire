//! The rule for invisible characters, through the cases the client runs too
//! (`invisible` in `api/plugin-ui-cases.json`), shown text, and file names.

use bw_core::filename::sanitize;
use bw_core::ports::AuthChallenge;
use bw_core::text::{self, invisible};
use serde_json::Value;

const CASES: &str = include_str!("../../../../api/plugin-ui-cases.json");

fn cases() -> Vec<(String, String, String)> {
    let all: Value = serde_json::from_str(CASES).expect("the shared cases");
    let listed = all["invisible"]["cases"].as_array().expect("invisible cases");
    let field = |case: &Value, name: &str| case[name].as_str().expect(name).to_owned();
    listed
        .iter()
        .map(|case| (field(case, "about"), field(case, "raw"), field(case, "kept")))
        .collect()
}

#[test]
fn keeps_what_the_shared_cases_keep() {
    let cases = cases();
    assert!(cases.len() >= 20);
    for (about, raw, kept) in cases {
        assert_eq!(invisible::keep(&raw), kept, "{about}");
    }
}

#[test]
fn shown_text_and_file_names_follow_the_shared_cases() {
    for (about, raw, kept) in cases() {
        assert_eq!(text::shown(&raw), kept, "shown: {about}");
        assert_eq!(sanitize(&raw), kept, "file name: {about}");
    }
}

#[test]
fn applying_the_rule_again_changes_nothing_in_the_shared_cases() {
    for (about, raw, _) in cases() {
        let name = sanitize(&raw);
        assert_eq!(sanitize(&name), name, "file name: {about}");
        let shown = text::shown(&raw);
        assert_eq!(text::shown(&shown), shown, "shown: {about}");
    }
}

#[test]
fn the_classes_are_controls_formats_and_separators() {
    for invisible in [
        '\u{0}',
        '\u{9}',
        '\u{85}',
        '\u{ad}',
        '\u{200d}',
        '\u{2028}',
        '\u{2029}',
        '\u{e007f}',
    ] {
        assert!(invisible::is_invisible(invisible), "{invisible:?}");
    }
    for visible in ['a', ' ', '\u{a0}', '\u{94d}', '\u{fe0f}', '\u{1f3f4}'] {
        assert!(!invisible::is_invisible(visible), "{visible:?}");
    }
}

#[test]
fn the_character_test_reads_the_context() {
    let text: Vec<char> = "\u{1f469}\u{200d}\u{1f4bb}a\u{200d}b".chars().collect();
    assert!(invisible::is_kept(&text, 0));
    assert!(invisible::is_kept(&text, 1));
    assert!(!invisible::is_kept(&text, 4));
}

#[test]
fn a_joiner_is_judged_on_the_text_as_given() {
    assert_eq!(
        invisible::keep("\u{915}\u{94d}\u{200b}\u{200d}"),
        "\u{915}\u{94d}"
    );
    assert_eq!(
        invisible::keep("\u{628}\u{64b}\u{200c}\u{64b}\u{628}"),
        "\u{628}\u{64b}\u{200c}\u{64b}\u{628}"
    );
    assert_eq!(
        invisible::keep("\u{2764}\u{fe0f}\u{200c}\u{200d}\u{1f525}"),
        "\u{2764}\u{fe0f}\u{200d}\u{1f525}"
    );
}

#[test]
fn a_cut_shown_text_leaves_out_a_joiner_it_parted() {
    let raw = "aaaaaa\u{1f469}\u{200d}\u{1f4bb}b";
    assert_eq!(text::shown_within(raw, 10), raw);
    assert_eq!(text::shown_within(raw, 9), "aaaaaa\u{1f469}\u{2026}");
}

#[test]
fn a_cut_file_name_leaves_out_a_joiner_it_parted() {
    let stem = "a".repeat(248);
    let name = format!("{stem}\u{1f469}\u{200d}\u{1f4bb}");
    assert_eq!(sanitize(&name), format!("{stem}\u{1f469}"));
    let flag = format!(
        "{}\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
        "a".repeat(240)
    );
    assert_eq!(sanitize(&flag), format!("{}\u{1f3f4}", "a".repeat(240)));
}

#[test]
fn a_joiner_counts_toward_the_byte_cap() {
    let word = "\u{645}\u{6cc}\u{200c}\u{62e}";
    let cleaned = sanitize(&word.repeat(30));
    assert_eq!(cleaned, format!("{}\u{645}", word.repeat(28)));
}

#[test]
fn a_realm_follows_the_rule_before_and_after_its_cut() {
    let shown = AuthChallenge::shown_realm;
    assert_eq!(
        shown("\u{202e}Files\u{200b} of ann ").as_deref(),
        Some("Files of ann")
    );
    assert_eq!(
        shown("\u{1f469}\u{200d}\u{1f4bb} lab").as_deref(),
        Some("\u{1f469}\u{200d}\u{1f4bb} lab")
    );
    let hidden = format!("{}Files", "\u{200b}".repeat(200));
    assert_eq!(shown(&hidden).as_deref(), Some("Files"));
    let stem = "a".repeat(AuthChallenge::MAX_REALM_CHARS - 2);
    let parted = format!("{stem}\u{1f469}\u{200d}\u{1f4bb}");
    assert_eq!(shown(&parted), Some(format!("{stem}\u{1f469}")));
    assert_eq!(shown("\u{200b} \u{2028}"), None);
}
