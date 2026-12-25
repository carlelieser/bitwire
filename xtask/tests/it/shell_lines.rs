//! The check that the desktop shell writes to the terminal only through
//! its `logged` module (#296).

use std::fs;
use std::path::{Path, PathBuf};

use xtask::shell_lines::{CALLS, DirectWrite, check};

const LIB: &str = "apps/desktop/src/lib.rs";

/// A tree with `files`, each a path and its text.
fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    for (relative, text) in files {
        let path = root.path().join(relative);
        fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
        fs::write(path, text).expect("write the file");
    }
    root
}

fn found(root: &Path) -> Vec<(PathBuf, usize, &'static str)> {
    check(root)
        .expect("the check runs")
        .into_iter()
        .map(|DirectWrite { path, line, call }| (path, line, call))
        .collect()
}

#[test]
fn each_direct_write_in_the_shell_is_refused_by_file_line_and_call() {
    for call in CALLS {
        let text = format!("fn run() {{\n    std::io::{call};\n}}\n");
        let root = tree(&[(LIB, &text)]);

        assert_eq!(found(root.path()), [(PathBuf::from(LIB), 2, *call)], "{call}");
    }
}

#[test]
fn a_write_in_a_nested_module_is_refused() {
    let root = tree(&[(
        "apps/desktop/src/activation/system.rs",
        "fn report(line: &str) {\n    eprintln!(\"bitwire: {line}\");\n}\n",
    )]);

    assert_eq!(
        found(root.path()),
        [(
            PathBuf::from("apps/desktop/src/activation/system.rs"),
            2,
            "eprintln!"
        )]
    );
}

#[test]
fn the_logged_module_may_write() {
    let root = tree(&[
        (
            "apps/desktop/src/logged.rs",
            "fn write() {\n    eprintln!(\"line\");\n}\n",
        ),
        (
            "apps/desktop/src/logged/sink.rs",
            "fn write() {\n    std::io::stderr();\n}\n",
        ),
        (LIB, "fn run() {}\n"),
    ]);

    assert_eq!(found(root.path()), []);
}

/// The scan cannot tell where a test module ends whose `}` sits at
/// another indent than its `mod` line, or that never ends, so it fails
/// rather than skip what follows; it reads on after a misplaced end.
#[test]
fn a_test_module_with_no_closing_line_at_its_indent_is_refused() {
    let misplaced = "#[cfg(test)]\nmod tests {\n    fn t() {}\n  }\n\nfn run() {\n    eprintln!();\n}\n";
    let never = "fn run() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n";
    let root = tree(&[(LIB, misplaced), ("apps/desktop/src/window.rs", never)]);

    assert_eq!(
        found(root.path()),
        [
            (PathBuf::from(LIB), 2, "#[cfg(test)] mod"),
            (PathBuf::from(LIB), 7, "eprintln!"),
            (PathBuf::from("apps/desktop/src/window.rs"), 4, "#[cfg(test)] mod"),
        ]
    );
}

/// A check that reads nothing passes on nothing, so it fails instead.
#[test]
fn a_missing_or_empty_shell_folder_fails_the_check() {
    let missing = tree(&[("apps/other/src/lib.rs", "fn run() {}\n")]);
    let empty = tree(&[("apps/desktop/src/logged.rs", "fn write() {}\n")]);

    for root in [&missing, &empty] {
        let checked = check(root.path());

        assert!(checked.is_err(), "{checked:?}");
    }
}

#[test]
fn test_code_and_comments_may_write() {
    let inline = "fn run() {}\n\n#[cfg(test)]\nmod tests {\n    fn holder() {\n        eprintln!(\"locked\");\n    }\n}\n";
    let root = tree(&[
        (LIB, inline),
        (
            "apps/desktop/src/link/holder/linux_tests.rs",
            "fn t() { eprintln!(); }\n",
        ),
        ("apps/desktop/src/tray/tests.rs", "fn t() { dbg!(1); }\n"),
        ("apps/desktop/src/tray/tests/case.rs", "fn t() { println!(); }\n"),
        (
            "apps/desktop/src/window.rs",
            "// eprintln! is not used here\nfn run() {}\n",
        ),
    ]);

    assert_eq!(found(root.path()), []);
}

#[test]
fn a_write_after_an_inline_test_module_is_refused() {
    let text = "#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n\nfn run() {\n    dbg!(1);\n}\n";
    let root = tree(&[(LIB, text)]);

    assert_eq!(found(root.path()), [(PathBuf::from(LIB), 7, "dbg!")]);
}

#[test]
fn a_name_that_only_ends_in_a_call_is_not_one() {
    let text = "fn run() {\n    my_eprintln!(\"x\");\n    write_stdout();\n}\n";
    let root = tree(&[(LIB, text)]);

    assert_eq!(found(root.path()), []);
}

#[test]
fn the_desktop_shell_writes_only_through_logged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    let found = check(&root).expect("the check runs");

    assert!(found.is_empty(), "{found:#?}");
}
