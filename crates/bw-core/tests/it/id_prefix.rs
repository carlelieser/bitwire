use bw_core::id_prefix::IdPrefix;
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
