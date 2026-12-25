//! The program itself: exit statuses.

use crate::support::{Running, Setup, Unreachable, run_with};
use std::process::Command;

fn bitwire() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bitwire"))
}

#[test]
fn without_an_engine_and_with_no_spawn_it_exits_3() {
    let dir = tempfile::tempdir().expect("temp dir");

    let output = bitwire()
        .args(["config", "show", "--no-spawn", "--data-dir"])
        .arg(dir.path().join("data"))
        .output()
        .expect("run bitwire");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "error: Bitwire engine isn't running.\nhint: run the command without --no-spawn to start it.\n"
    );
}

#[tokio::test]
async fn an_unreachable_engine_exits_3_and_a_bad_key_exits_2_without_asking_it() {
    let show = run_with(&["config", "show"], |_| Unreachable).await;
    let unknown = run_with(&["config", "get", "connections.per_jobs"], |_| Unreachable).await;

    assert_eq!(show.code, 3);
    assert_eq!(unknown.code, 2);
    assert_eq!(
        unknown.err,
        "error: unknown setting 'connections.per_jobs'\nhint: run 'bitwire config show' to list the settings.\n"
    );
}

#[tokio::test]
async fn a_command_line_that_is_not_one_is_a_usage_error_and_help_succeeds() {
    let server = Running::start(Setup::default()).await;

    let missing = server.bitwire(&["config", "set", "connections.per_job"]).await;
    let help = server.bitwire(&["config", "reset", "--help"]).await;

    assert_eq!((missing.code, missing.out.as_str()), (2, ""));
    assert!(missing.err.starts_with("error:"), "{}", missing.err);
    assert_eq!(help.code, 0);
    assert!(help.out.contains("except the category lists"), "{}", help.out);
    assert!(help.out.contains("Examples:"), "{}", help.out);
}

/// P-125 item 3: text that leaves Bitwire as plain text, here the program's help, version and
/// errors, never carries a direction mark (U+2066 to U+2069, U+200E, U+200F).
#[test]
fn the_programs_text_carries_no_direction_marks() {
    let marks = |text: &str| {
        text.chars()
            .any(|c| matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}'))
    };
    let runs: [&[&str]; 6] = [
        &["--help"],
        &["--version"],
        &["add", "--help"],
        &["config", "reset", "--help"],
        &["ls", "--help"],
        &["config", "get", "connections.per_jobs", "--no-spawn"],
    ];

    for args in runs {
        let output = bitwire().args(args).output().expect("run bitwire");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        assert!(!text.is_empty(), "{args:?} printed nothing");
        assert!(!marks(&text), "{args:?} printed a direction mark: {text}");
    }
}
