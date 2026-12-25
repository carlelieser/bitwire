//! The check that the fuzz lock holds the workspace lock's versions.

use std::path::Path;

use xtask::fuzz_lock::{Lock, Mismatch, check, mismatches};

const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";
const GIT_ZIP: &str = "git+https://github.com/zip-rs/zip2?rev=abc#abc";

fn lock(packages: &[(&str, &str)]) -> Lock {
    lock_from(
        &packages
            .iter()
            .map(|(name, version)| (*name, *version, None))
            .collect::<Vec<_>>(),
    )
}

fn lock_from(packages: &[(&str, &str, Option<&str>)]) -> Lock {
    let text: String = packages
        .iter()
        .map(|(name, version, source)| {
            let source = source
                .map(|source| format!("source = \"{source}\"\n"))
                .unwrap_or_default();
            format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n{source}\n")
        })
        .collect();
    Lock::parse(&format!("version = 4\n\n{text}")).expect("parsed")
}

#[test]
fn the_repository_locks_agree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    assert_eq!(check(&root).expect("checked"), []);
}

#[test]
fn equal_versions_pass() {
    let workspace = lock(&[("zip", "9.0.5"), ("serde", "1.0.228")]);
    let fuzz = lock(&[("zip", "9.0.5"), ("serde", "1.0.228")]);

    assert_eq!(mismatches(&workspace, &fuzz), []);
}

#[test]
fn a_different_zip_fails_and_is_named() {
    let workspace = lock(&[("zip", "9.0.5"), ("serde", "1.0.228")]);
    let fuzz = lock(&[("zip", "9.1.0"), ("serde", "1.0.228")]);

    let found = mismatches(&workspace, &fuzz);

    let expected = Mismatch {
        name: "zip".to_owned(),
        workspace_sources: vec!["path".to_owned()],
        fuzz_sources: vec!["path".to_owned()],
        workspace: vec!["9.0.5".to_owned()],
        fuzz: vec!["9.1.0".to_owned()],
    };
    assert_eq!(found, [expected]);
    assert_eq!(
        found[0].to_string(),
        "zip: fuzz/Cargo.lock has 9.1.0, Cargo.lock has 9.0.5"
    );
}

#[test]
fn a_crate_in_only_one_lock_is_ignored() {
    let workspace = lock(&[("zip", "9.0.5"), ("tokio", "1.48.0")]);
    let fuzz = lock(&[("zip", "9.0.5"), ("libfuzzer-sys", "0.4.10")]);

    assert_eq!(mismatches(&workspace, &fuzz), []);
}

#[test]
fn a_fuzz_version_among_the_workspace_versions_passes() {
    let workspace = lock(&[("syn", "2.0.119"), ("syn", "3.0.10")]);
    let fuzz = lock(&[("syn", "2.0.119")]);

    assert_eq!(mismatches(&workspace, &fuzz), []);
}

#[test]
fn a_fuzz_version_the_workspace_lacks_fails() {
    let workspace = lock(&[("syn", "2.0.119"), ("syn", "3.0.10")]);
    let fuzz = lock(&[("syn", "2.0.119"), ("syn", "2.0.120")]);

    let found = mismatches(&workspace, &fuzz);

    let expected = Mismatch {
        name: "syn".to_owned(),
        workspace_sources: vec!["path".to_owned()],
        fuzz_sources: vec!["path".to_owned()],
        workspace: vec!["2.0.119".to_owned(), "3.0.10".to_owned()],
        fuzz: vec!["2.0.119".to_owned(), "2.0.120".to_owned()],
    };
    assert_eq!(found, [expected]);
    assert_eq!(
        found[0].to_string(),
        "syn: fuzz/Cargo.lock has 2.0.119, 2.0.120, Cargo.lock has 2.0.119, 3.0.10"
    );
}

#[test]
fn the_same_source_passes() {
    let workspace = lock_from(&[("zip", "9.0.5", Some(REGISTRY))]);
    let fuzz = lock_from(&[("zip", "9.0.5", Some(REGISTRY))]);

    assert_eq!(mismatches(&workspace, &fuzz), []);
}

#[test]
fn a_registry_crate_against_a_git_one_fails_naming_both_sources() {
    let workspace = lock_from(&[("zip", "9.0.5", Some(REGISTRY))]);
    let fuzz = lock_from(&[("zip", "9.0.5", Some(GIT_ZIP))]);

    let found = mismatches(&workspace, &fuzz);

    let expected = Mismatch {
        name: "zip".to_owned(),
        workspace_sources: vec![REGISTRY.to_owned()],
        fuzz_sources: vec![GIT_ZIP.to_owned()],
        workspace: vec!["9.0.5".to_owned()],
        fuzz: vec!["9.0.5".to_owned()],
    };
    assert_eq!(found, [expected]);
    assert_eq!(
        found[0].to_string(),
        "zip: fuzz/Cargo.lock has 9.0.5 from git+https://github.com/zip-rs/zip2?rev=abc#abc, Cargo.lock has 9.0.5 from registry+https://github.com/rust-lang/crates.io-index"
    );
}

#[test]
fn a_registry_crate_against_a_path_one_fails() {
    let workspace = lock_from(&[("zip", "9.0.5", Some(REGISTRY))]);
    let fuzz = lock_from(&[("zip", "9.0.5", None)]);

    let found = mismatches(&workspace, &fuzz);

    let expected = Mismatch {
        name: "zip".to_owned(),
        workspace_sources: vec![REGISTRY.to_owned()],
        fuzz_sources: vec!["path".to_owned()],
        workspace: vec!["9.0.5".to_owned()],
        fuzz: vec!["9.0.5".to_owned()],
    };
    assert_eq!(found, [expected]);
    assert_eq!(found[0].fuzz_sources, ["path"]);
}

#[test]
fn a_missing_lock_file_is_an_error_naming_it() {
    let error =
        check(Path::new("/nonexistent/bitwire-fuzz-lock-test")).expect_err("a missing lock file is an error");

    assert!(error.starts_with("Cargo.lock: "));
}

#[test]
fn a_malformed_lock_is_an_error() {
    assert!(Lock::parse("[[package]\nname = ").is_err());
}

#[test]
fn a_lock_with_no_packages_parses_and_compares_nothing() {
    let empty = Lock::parse("version = 4\n").expect("parsed");

    assert_eq!(mismatches(&lock(&[("zip", "9.0.5")]), &empty), []);
    assert_eq!(mismatches(&empty, &lock(&[("zip", "9.0.5")])), []);
}
