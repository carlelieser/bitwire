use std::path::{Path, PathBuf};

use xtask::test_time::check;

fn path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

#[test]
fn repository_test_code_never_waits_on_real_time() {
    let findings = check(&path("..")).expect("scan the repository");

    assert_eq!(findings, []);
}

#[test]
fn real_sleeps_clock_reads_and_unpaused_timers_are_found() {
    let findings = check(&path("tests/fixtures/real-time")).expect("scan the fixture");

    let found: Vec<(PathBuf, usize)> = findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect();
    let real = PathBuf::from("crates/demo/tests/real.rs");
    let expected = [
        (PathBuf::from("crates/demo/src/lib.rs"), 10),
        (real.clone(), 5),
        (real.clone(), 6),
        (real, 8),
    ];
    assert_eq!(found, expected);
}

#[test]
fn settling_by_a_yield_and_a_clock_moved_on_threads_are_found() {
    let findings = check(&path("tests/fixtures/settling")).expect("scan the fixture");

    let found: Vec<(PathBuf, usize)> = findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect();
    let settles = PathBuf::from("crates/demo/tests/settles.rs");
    assert_eq!(found, [(settles.clone(), 7), (settles, 8)]);
}

#[test]
fn test_support_library_code_that_waits_on_real_time_is_found() {
    let findings = check(&path("tests/fixtures/support-time")).expect("scan the fixture");

    let found: Vec<(PathBuf, usize)> = findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect();
    let server = PathBuf::from("crates/bw-testkit/src/server.rs");
    assert_eq!(found, [(server.clone(), 10), (server.clone(), 14), (server, 19)]);
}

#[test]
fn tokio_timers_in_paused_tests_over_real_sockets_are_found() {
    let findings = check(&path("tests/fixtures/paused-sockets")).expect("scan the fixture");

    let found: Vec<(PathBuf, usize)> = findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect();
    let bounded = PathBuf::from("crates/demo/tests/bounded.rs");
    assert_eq!(found, [(bounded.clone(), 11), (bounded, 12)]);
}

#[test]
fn every_allowed_file_exists_and_says_why() {
    let root = path("..");
    let allowed = xtask::test_time::ALLOWED.iter();

    for (allowed, reason) in allowed.chain(xtask::paused_sockets::ALLOWED) {
        assert!(root.join(allowed).is_file(), "{allowed} is not a file");
        assert!(!reason.trim().is_empty(), "{allowed} has no reason");
    }
}

fn found_in(fixture: &str) -> Vec<(PathBuf, usize)> {
    let findings = check(&path(&format!("tests/fixtures/hang-guard/{fixture}"))).expect("scan the fixture");
    findings
        .into_iter()
        .map(|finding| (finding.path, finding.line))
        .collect()
}

#[test]
fn a_clock_read_marked_as_a_hang_guard_with_a_reason_passes() {
    assert_eq!(found_in("marked"), []);
}

#[test]
fn a_clock_read_without_the_marker_is_found() {
    let guarded = PathBuf::from("crates/demo/tests/guarded.rs");

    assert_eq!(found_in("unmarked"), [(guarded, 3)]);
}

#[test]
fn a_hang_guard_marker_with_an_empty_reason_is_found() {
    let guarded = PathBuf::from("crates/demo/tests/guarded.rs");

    assert_eq!(found_in("empty-reason"), [(guarded, 3)]);
}

#[test]
fn a_fourth_hang_guard_in_the_workspace_is_found() {
    let second = PathBuf::from("crates/demo/tests/second.rs");

    assert_eq!(found_in("over-cap"), [(second, 4)]);
}
