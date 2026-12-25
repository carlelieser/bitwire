//! The indexed look-up of claims against a plain scan, which stays here
//! as the oracle. Claims fold every component by the strictest rule,
//! whatever the volume (ARCHITECTURE §7.5).

use std::path::{Path, PathBuf};

use bw_core::ids::JobId;
use bw_core::path::{NameFolding, TargetPath};

use super::{Claim, Claims};

/// The job every claim here is held by.
const OWNER: JobId = JobId::from_parts(0, 1);

const COMPOSED: &str = "caf\u{e9}.txt";
const DECOMPOSED: &str = "cafe\u{301}.txt";

fn folder(name: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    PathBuf::from(root).join(name)
}

fn target(folder_name: &str, name: &str) -> TargetPath {
    TargetPath::new(folder(folder_name).join(name)).expect("an absolute path")
}

fn key(path: &Path) -> Vec<String> {
    NameFolding::STRICTEST.path_key(path)
}

/// Whether `target`, or its part, is a held file or its part, or inside a
/// held tree, or a tree that holds one: the look-up as a scan.
fn scanned(held: &[Claim], wanted: &Claim) -> bool {
    let (own, part) = (key(wanted.path().as_path()), key(&wanted.path().part_path()));
    held.iter().any(|claim| {
        let (other, other_part) = (key(claim.path().as_path()), key(&claim.path().part_path()));
        let is_named = own == other || own == other_part || part == other;
        let is_in_held = matches!(claim, Claim::Tree(_)) && own.starts_with(&other);
        let holds_held = matches!(wanted, Claim::Tree(_)) && other.starts_with(&own);
        is_named || is_in_held || holds_held
    })
}

fn insert(claims: &mut Claims, target: TargetPath) {
    claims.insert(OWNER, vec![Claim::File(target)]);
}

fn holds(claims: &Claims, target: &TargetPath) -> bool {
    claims.holds(&[Claim::File(target.clone())])
}

fn claims_of(targets: &[TargetPath]) -> Claims {
    let mut claims = Claims::default();
    for target in targets {
        insert(&mut claims, target.clone());
    }
    claims
}

#[test]
fn composed_and_decomposed_names_are_one_name_on_any_volume() {
    let claims = claims_of(&[target("a", COMPOSED)]);

    assert!(holds(&claims, &target("a", DECOMPOSED)));
    assert!(holds(&claims, &target("a", "CAF\u{c9}.txt")));
}

#[test]
fn folders_spelled_in_another_case_are_one_folder() {
    let claims = claims_of(&[target("Downloads", "report.pdf")]);

    assert!(holds(&claims, &target("downloads", "REPORT.pdf")));
    assert!(!holds(&claims, &target("uploads", "report.pdf")));
}

#[test]
fn releasing_one_of_two_targets_of_one_folded_name_keeps_the_name_held() {
    let upper = target("a", "Report.pdf");
    let lower = target("a", "report.pdf");
    let mut claims = claims_of(&[upper.clone(), lower.clone()]);
    assert!(holds(&claims, &target("a", "REPORT.pdf")));

    claims.release(&upper);

    assert!(holds(&claims, &target("a", "REPORT.pdf")));
    claims.release(&lower);
    assert!(!holds(&claims, &target("a", "REPORT.pdf")));
}

#[test]
fn releasing_a_path_two_jobs_hold_gives_up_one_claim() {
    let shared = target("a", "file.bin");
    let mut claims = claims_of(&[shared.clone(), shared.clone()]);

    claims.release(&shared);

    assert!(holds(&claims, &shared));
    claims.release(&shared);
    assert!(!holds(&claims, &shared));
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

    assert!(holds(&claims, &target("a", &part_name)));
    insert(&mut claims, target("b", &part_name));
    assert!(holds(&claims, &target("b", "file.bin")));
    assert!(!holds(&claims, &target("c", "file.bin")));
}

/// Names that fold together, and part names.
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

fn random_claim(random: &mut fastrand::Rng) -> Claim {
    let folder_name = ["a", "A", "b", "a/a.bin", "A/A.BIN"][random.usize(..5)];
    let target = target(folder_name, NAMES[random.usize(..NAMES.len())]);
    if random.bool() {
        Claim::Tree(target)
    } else {
        Claim::File(target)
    }
}

#[test]
fn the_index_answers_as_the_scan_over_random_claims_and_releases() {
    let mut random = fastrand::Rng::with_seed(0x00c1_a1b5);
    for _ in 0..200 {
        let mut claims = Claims::default();
        let mut held: Vec<Claim> = Vec::new();
        for _ in 0..40 {
            let claim = random_claim(&mut random);
            match random.usize(..3) {
                0 => {
                    claims.insert(OWNER, vec![claim.clone()]);
                    held.push(claim);
                }
                1 => {
                    claims.release(claim.path());
                    if let Some(index) = held.iter().rposition(|kept| kept.path() == claim.path()) {
                        held.swap_remove(index);
                    }
                }
                _ => {
                    let expected = scanned(&held, &claim);
                    let found = claims.holds(std::slice::from_ref(&claim));
                    assert_eq!(found, expected, "{claim:?}, holding {held:?}");
                }
            }
        }
    }
}
