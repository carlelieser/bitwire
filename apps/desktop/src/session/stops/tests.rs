use std::fs;

use serde_json::json;

use super::{EndedBy, KeepsStopping, has_crash_report, kept_stopping, last_stop};
#[cfg(unix)]
use crate::link::Exit;
use crate::link::TokioClock;

#[cfg(unix)]
fn ended_by_signal(signal: libc::c_int) -> EndedBy {
    use std::os::unix::process::ExitStatusExt;

    EndedBy::of(Exit::from(std::process::ExitStatus::from_raw(signal)))
}

#[cfg(unix)]
#[test]
fn three_early_ends_the_last_by_sigsegv_tell_engine_keeps_stopping_with_that_signal() {
    let stops = KeepsStopping {
        ended_by: ended_by_signal(libc::SIGSEGV),
        has_crash_report: true,
    };

    let told = serde_json::to_value(super::Change::Failed(kept_stopping(3, stops))).expect("JSON");

    let expected = json!({
        "kind": "failed",
        "cause": "",
        "reason": "engineKeepsStopping",
        "generation": 3,
        "endedBy": { "kind": "signal", "signal": "SIGSEGV" },
        "hasCrashReport": true,
    });
    assert_eq!(told, expected);
}

#[cfg(unix)]
#[test]
fn an_engine_that_exited_tells_its_code_and_an_unnamed_signal_its_number() {
    use std::os::unix::process::ExitStatusExt;

    let exited = EndedBy::of(Exit::from(std::process::ExitStatus::from_raw(3 << 8)));

    assert_eq!(exited, EndedBy::Exit { code: 3 });
    let unnamed = EndedBy::Signal {
        signal: "37".to_owned(),
    };
    assert_eq!(ended_by_signal(37), unnamed);
}

#[tokio::test]
async fn an_early_end_of_an_engine_the_shell_did_not_start_is_unknown() {
    let stops = last_stop(None, &TokioClock, None).await;

    let unknown = KeepsStopping {
        ended_by: EndedBy::Unknown,
        has_crash_report: false,
    };
    assert_eq!(stops, unknown);
    let told = serde_json::to_value(&stops.ended_by).expect("JSON");
    assert_eq!(told, json!({ "kind": "unknown" }));
}

#[test]
fn a_crash_report_counts_only_when_that_engine_saved_it() {
    let data_dir = tempfile::tempdir().expect("temp dir");
    let crashes = data_dir.path().join("crashes");
    fs::create_dir(&crashes).expect("crashes folder");
    fs::write(crashes.join("1766590212-4120-0.json"), "{}").expect("a report");

    let found = [4120, 4121].map(|pid| has_crash_report(data_dir.path(), pid));

    assert_eq!(found, [true, false]);
}
