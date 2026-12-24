use bw_core::id_prefix::{IdPrefix, distinguishing_length};
use bw_core::ids::JobId;

#[test]
fn a_prefix_of_4_to_26_crockford_characters_is_taken_in_either_case() {
    for text in [
        "0123",
        "abcd",
        "01HF8Q2K0000000000000000QQ",
        "01hf8q2k0000000000000000qq",
    ] {
        assert!(IdPrefix::parse(text).is_ok(), "{text}");
    }
}

#[test]
fn a_prefix_of_another_length_or_with_another_character_is_refused() {
    let too_long = "0".repeat(27);
    for text in [
        "",
        "012",
        too_long.as_str(),
        "0123U",
        "0123I",
        "0123L",
        "0123O",
        "012é",
        "01 2",
    ] {
        assert!(IdPrefix::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_prefix_covers_the_range_of_ids_that_start_with_it() {
    let prefix = IdPrefix::parse("01hf").expect("prefix");

    assert_eq!(prefix.first(), "01HF0000000000000000000000");
    assert_eq!(prefix.last(), "01HFZZZZZZZZZZZZZZZZZZZZZZ");
}

#[test]
fn a_prefix_matches_the_ids_that_start_with_it() {
    let id = JobId::from_parts(1_700_000_000_000, 42);
    let text = id.to_string();

    assert!(IdPrefix::parse(&text[..4]).expect("prefix").matches(&id));
    assert!(
        IdPrefix::parse(&text.to_lowercase())
            .expect("prefix")
            .matches(&id)
    );
    assert!(!IdPrefix::parse("7ZZZ").expect("prefix").matches(&id));
}

const MIDDLE: &str = "01BX5ZZKBKACTAV9WEVGEMMVR2";

#[test]
fn a_length_is_one_more_than_the_longest_prefix_shared_with_a_neighbour() {
    let before = Some("01BX5ZZKBKACTAV9WEVGEMMVR1");
    let after = Some("01BX5ZZKBKACTAV9WEVGEMMVY0");

    assert_eq!(distinguishing_length(MIDDLE, [before, after]), 26);
    assert_eq!(
        distinguishing_length(MIDDLE, [Some("01D39ZY06FGSCTVN4T2V9PKHFZ"), None]),
        3
    );
    assert_eq!(
        distinguishing_length(MIDDLE, [None, Some("01BX5Z0000000000000000000")]),
        7
    );
}

#[test]
fn an_id_without_neighbours_needs_one_character() {
    assert_eq!(distinguishing_length(MIDDLE, [None, None]), 1);
    assert_eq!(
        distinguishing_length(MIDDLE, [Some("7ZZZZZZZZZZZZZZZZZZZZZZZZZ"), None]),
        1
    );
}
