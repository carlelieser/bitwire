//! The indexed look-up of claims against the plain scan it replaced, which
//! stays here as the oracle.

use std::path::PathBuf;

use bw_core::path::{NameFolding, TargetPath};

use super::{Claim, Claims};

const EXACT: NameFolding = NameFolding {
    is_case_insensitive: false,
    is_normalization_insensitive: false,
};
const CASE: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: false,
};
const NORMALIZATION: NameFolding = NameFolding {
    is_case_insensitive: false,
    is_normalization_insensitive: true,
};
const BOTH: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: true,
};
const FOLDINGS: [NameFolding; 4] = [EXACT, CASE, NORMALIZATION, BOTH];

const COMPOSED: &str = "caf\u{e9}.txt";
const DECOMPOSED: &str = "cafe\u{301}.txt";

fn folder(name: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    PathBuf::from(root).join(name)
}

fn target(folder_name: &str, name: &str) -> TargetPath {
    TargetPath::new(folder(folder_name).join(name)).expect("an absolute path")
}

/// Whether `target`, or its part, has a name a held target or its part
/// has: the look-up as it was before the index.
fn scanned(held: &[TargetPath], target: &TargetPath, folding: NameFolding) -> bool {
    let part = target.part_path();
    held.iter().any(|held| {
        let is_its_part = folding.is_same(&held.part_path(), target.as_path());
        folding.is_same(held.as_path(), target.as_path())
            || is_its_part
            || folding.is_same(held.as_path(), &part)
    })
}

fn insert(claims: &mut Claims, target: TargetPath) {
    claims.insert(vec![Claim::File(target)]);
}

fn holds(claims: &mut Claims, target: &TargetPath, folding: NameFolding) -> bool {
    claims.holds(&[Claim::File(target.clone())], folding)
}

fn claims_of(targets: &[TargetPath]) -> Claims {
    let mut claims = Claims::default();
    for target in targets {
        insert(&mut claims, target.clone());
    }
    claims
}

#[test]
fn composed_and_decomposed_names_are_one_name_only_where_the_volume_folds_them() {
    let mut claims = claims_of(&[target("a", COMPOSED)]);
    let decomposed = target("a", DECOMPOSED);

    assert!(holds(&mut claims, &decomposed, NORMALIZATION));
    assert!(holds(&mut claims, &decomposed, BOTH));
    assert!(!holds(&mut claims, &decomposed, EXACT));
    assert!(!holds(&mut claims, &decomposed, CASE));
}

#[test]
fn one_claims_answers_for_two_volumes_that_fold_names_apart() {
    let mut claims = claims_of(&[target("a", "Report.pdf")]);
    let lower = target("a", "report.pdf");

    assert!(!holds(&mut claims, &lower, EXACT));
    assert!(holds(&mut claims, &lower, CASE));
    insert(&mut claims, target("a", "notes.txt"));

    assert!(holds(&mut claims, &target("a", "NOTES.txt"), CASE));
    assert!(!holds(&mut claims, &target("a", "NOTES.txt"), EXACT));
    assert!(holds(&mut claims, &target("a", "notes.txt"), EXACT));
}

#[test]
fn releasing_one_of_two_targets_of_one_folded_name_keeps_the_name_held() {
    let upper = target("a", "Report.pdf");
    let lower = target("a", "report.pdf");
    let mut claims = claims_of(&[upper.clone(), lower.clone()]);
    assert!(holds(&mut claims, &target("a", "REPORT.pdf"), CASE));

    claims.release(&upper);

    assert!(holds(&mut claims, &target("a", "REPORT.pdf"), CASE));
    claims.release(&lower);
    assert!(!holds(&mut claims, &target("a", "REPORT.pdf"), CASE));
}

#[test]
fn a_release_before_any_look_up_is_seen_by_the_first_one() {
    let held = target("a", "file.bin");
    let mut claims = claims_of(&[held.clone(), target("a", "other.bin")]);

    claims.release(&held);

    assert!(!holds(&mut claims, &held, EXACT));
    assert!(holds(&mut claims, &target("a", "other.bin"), EXACT));
}

#[test]
fn a_name_is_held_by_a_part_and_a_part_by_a_name() {
    let mut claims = claims_of(&[target("a", "file.bin")]);
    let part_name = target("a", "file.bin").part_path();
    let part_name = part_name
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();

    assert!(holds(&mut claims, &target("a", &part_name), EXACT));
    insert(&mut claims, target("b", &part_name));
    assert!(holds(&mut claims, &target("b", "file.bin"), EXACT));
    assert!(!holds(&mut claims, &target("c", "file.bin"), EXACT));
}

/// Names that fold together in some ways and not others, and part names.
const NAMES: [&str; 8] = [
    "a.bin",
    "A.bin",
    COMPOSED,
    DECOMPOSED,
    "CAF\u{c9}.txt",
    "a.bin.bwpart",
    "A.BIN.bwpart",
    "b.bin",
];

fn random_target(random: &mut fastrand::Rng) -> TargetPath {
    let folder_name = ["a", "b"][random.usize(..2)];
    target(folder_name, NAMES[random.usize(..NAMES.len())])
}

#[test]
fn the_index_answers_as_the_scan_over_random_claims_and_releases() {
    let mut random = fastrand::Rng::with_seed(0x00c1_a1b5);
    for _ in 0..200 {
        let mut claims = Claims::default();
        let mut held: Vec<TargetPath> = Vec::new();
        for _ in 0..40 {
            let target = random_target(&mut random);
            match random.usize(..3) {
                0 => {
                    insert(&mut claims, target.clone());
                    held.push(target);
                }
                1 => {
                    claims.release(&target);
                    if let Some(index) = held.iter().position(|kept| *kept == target) {
                        held.swap_remove(index);
                    }
                }
                _ => {
                    let folding = FOLDINGS[random.usize(..FOLDINGS.len())];
                    let expected = scanned(&held, &target, folding);
                    assert_eq!(
                        holds(&mut claims, &target, folding),
                        expected,
                        "{target:?} under {folding:?}, holding {held:?}"
                    );
                }
            }
        }
    }
}
