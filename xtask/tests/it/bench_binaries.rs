//! Which binaries a run measures, and whether they are as new as the source.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use xtask::measure::binaries::{check, newest_source_commit, release_dir, stale};

#[test]
fn the_release_folder_follows_cargo_target_dir() {
    let root = Path::new("/work/bitwire");

    assert_eq!(release_dir(root, None), Path::new("/work/bitwire/target/release"));
    assert_eq!(
        release_dir(root, Some(OsStr::new("/elsewhere/target"))),
        Path::new("/elsewhere/target/release")
    );
    assert_eq!(
        release_dir(root, Some(OsStr::new("out"))),
        Path::new("/work/bitwire/out/release")
    );
}

#[test]
fn a_binary_older_than_the_source_is_stale() {
    let built = UNIX_EPOCH + Duration::from_secs(1000);
    let binary = Path::new("target/release/bitwired");

    let old = stale(binary, built, UNIX_EPOCH + Duration::from_secs(1090)).expect("stale");
    assert!(old.contains("built 90 s before the newest commit"), "{old}");
    assert!(old.contains("target/release/bitwired"), "{old}");
    assert!(stale(binary, built, built).is_none());
    assert!(stale(binary, built, UNIX_EPOCH).is_none());
}

fn git(folder: &Path, args: &[&str], at: &str) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_AUTHOR_DATE", at)
        .env("GIT_COMMITTER_DATE", at)
        .current_dir(folder)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?}");
}

fn commit(folder: &Path, file: &str, at: &str) {
    let path = folder.join(file);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    std::fs::write(&path, at).expect("write");
    git(folder, &["add", "."], at);
    git(folder, &["commit", "-m", file], at);
}

#[test]
fn the_newest_source_commit_ignores_commits_that_touch_no_source() {
    let repo = tempfile::tempdir().expect("temp dir");
    git(repo.path(), &["init", "-q"], "1000000000 +0000");
    commit(repo.path(), "crates/a/src/lib.rs", "1000000100 +0000");
    commit(repo.path(), "docs/notes.md", "1000000900 +0000");

    let newest = newest_source_commit(repo.path()).expect("a commit time");

    assert_eq!(newest, UNIX_EPOCH + Duration::from_secs(1_000_000_100));
}

#[test]
fn a_missing_binary_is_an_error_not_a_skip() {
    let repo = tempfile::tempdir().expect("temp dir");

    let failed = check(&repo.path().join("bitwired"), repo.path()).expect_err("missing");

    assert!(failed.contains("is not built"), "{failed}");
}
