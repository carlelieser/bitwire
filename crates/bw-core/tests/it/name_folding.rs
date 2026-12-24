//! A volume's name key joins every pair of names NTFS or APFS holds as one.
//! The oracles are written here from what each file system does, not from
//! the key: NTFS upper-cases each UTF-16 unit alone through its `$UpCase`
//! table, which is Unicode's Simple_Uppercase_Mapping on the BMP and leaves
//! each surrogate, so every supplementary character, as it is; APFS folds
//! the decomposed name with full Unicode case folding, taken here from
//! `icu_casemap`.

use bw_core::path::NameFolding;
use icu_casemap::CaseMapper;
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use unicode_normalization::UnicodeNormalization;

const IGNORES_CASE: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: false,
};
const APFS: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: true,
};

fn ntfs_form(name: &str) -> String {
    let mapper = CaseMapper::new();
    name.chars()
        .map(|character| match u16::try_from(u32::from(character)) {
            Ok(_) => mapper.simple_uppercase(character),
            Err(_) => character,
        })
        .collect()
}

fn apfs_form(name: &str) -> String {
    let decomposed: String = name.nfd().collect();
    CaseMapper::new().fold_string(&decomposed).nfd().collect()
}

#[test]
fn names_case_folding_joins_are_one_name() {
    let pairs = [
        ("\u{3c2}", "\u{3c3}"),
        ("\u{17f}", "s"),
        ("\u{b5}", "\u{3bc}"),
        ("\u{3d0}", "\u{3b2}"),
        ("\u{1e9b}", "\u{1e61}"),
        ("stra\u{df}e", "STRASSE"),
        ("\u{1e9e}", "ss"),
        ("\u{212a}", "k"),
        ("\u{131}", "i"),
        ("\u{fb03}", "ffi"),
    ];
    for folding in [IGNORES_CASE, APFS] {
        for (one, other) in pairs {
            assert_eq!(
                folding.key(one),
                folding.key(other),
                "{one:?} and {other:?} under {folding:?}"
            );
        }
    }
}

#[test]
fn a_volume_that_compares_case_keeps_cased_names_apart() {
    let folding = NameFolding::default();
    assert_ne!(folding.key("\u{3c2}"), folding.key("\u{3c3}"));
    assert_ne!(folding.key("Report"), folding.key("report"));
}

#[test]
fn only_a_normalization_blind_volume_joins_composed_and_decomposed_forms() {
    assert_eq!(APFS.key("\u{c5}"), APFS.key("a\u{30a}"));
    assert_eq!(APFS.key("\u{212b}"), APFS.key("\u{e5}"));
    assert_ne!(IGNORES_CASE.key("\u{e9}"), IGNORES_CASE.key("e\u{301}"));
}

#[test]
fn the_strictest_folding_joins_composed_and_decomposed_forms() {
    assert_eq!(
        NameFolding::STRICTEST.key("\u{c5}"),
        NameFolding::STRICTEST.key("a\u{30a}")
    );
}

#[test]
fn a_path_key_folds_every_folder_on_the_way() {
    let key = |path: &str| NameFolding::STRICTEST.path_key(std::path::Path::new(path));

    assert_eq!(key("/x/Downloads/album/a"), key("/x/downloads/ALBUM/a"));
    assert!(key("/x/downloads/album/b").starts_with(&key("/x/Downloads/album")));
    assert!(!key("/x/album2").starts_with(&key("/x/album")));
}

fn tricky() -> impl Strategy<Value = String> {
    let mut pieces = vec![
        "a", "A", "S", "s", "\u{17f}", "\u{df}", "\u{1e9e}", "\u{3c2}", "\u{3a3}", "\u{3c3}", "\u{b5}",
        "\u{3bc}", "\u{3d0}", "\u{392}", "\u{1e9b}", "\u{1e60}", "\u{131}", "I", "\u{130}", "\u{212a}",
        "\u{212b}", "\u{e5}", "a\u{30a}", "\u{1f0}", "J\u{30c}", "\u{fb00}", "\u{fb03}", "ffi", "\u{1fb7}",
        "\u{1f80}", "\u{345}", "\u{390}", "\u{1fb3}", "\u{1fbc}", ".",
    ];
    pieces.extend(["\u{10428}", "\u{10400}", "\u{ab70}", "\u{13a0}"]);
    let pieces = prop::sample::select(pieces);
    let tricky = prop::collection::vec(pieces, 0..8).prop_map(|pieces| pieces.concat());
    prop_oneof![tricky, "\\PC{0,12}"]
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x00f0_1d5e),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_name_and_its_ntfs_form_share_a_key(name in tricky()) {
        let form = ntfs_form(&name);
        prop_assert_eq!(IGNORES_CASE.key(&name), IGNORES_CASE.key(&form));
        prop_assert_eq!(APFS.key(&name), APFS.key(&form));
    }

    #[test]
    fn a_name_and_its_apfs_form_share_a_key(name in tricky()) {
        prop_assert_eq!(APFS.key(&name), APFS.key(&apfs_form(&name)));
    }
}

#[test]
fn an_ascii_name_folds_as_any_other() {
    for folding in [IGNORES_CASE, APFS, NameFolding::default()] {
        for name in ["Report.PDF", "a-Z_0", ""] {
            let widened = format!("{name}\u{e9}");
            let key = folding.key(&widened);
            assert_eq!(
                format!("{}{}", folding.key(name), folding.key("\u{e9}")),
                key,
                "{name:?}"
            );
        }
    }
}
