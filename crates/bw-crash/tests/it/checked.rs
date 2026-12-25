//! Reports are written only in a data folder this process checked itself,
//! and never through a link planted in it (#489): until the check passes
//! they wait in memory, bounded as a run's writing is (A-125).

use std::fs;

use bw_core::time::Timestamp;
use bw_crash::{Location, Process, Report, Reports};

use crate::support::{fatal_by_time, installed, panic_with, report_of};

#[test]
fn a_report_of_before_the_folder_is_there_is_written_once_it_passes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let (reports, switch, clock) = installed(&data);
    switch.set(true);
    clock.set(5);

    panic_with("early");
    assert!(!data.exists(), "the hook made the data folder");
    fs::create_dir(&data).expect("the engine makes it");
    reports.hold_run(Timestamp(9)).expect("the run's lock");

    assert_eq!(fatal_by_time(&reports), [(5, false)]);
}

/// A report not known to be fatal, of a panic from line `line`.
fn not_fatal_at(line: u32) -> Report {
    Report {
        fatal: false,
        location: Some(Location {
            file: "crates/a.rs".to_owned(),
            line,
        }),
        ..report_of(Process::Engine)
    }
}

#[test]
fn reports_wait_in_memory_under_the_runs_cap() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let reports = Reports::in_data_dir(&data);
    for line in 1..=11 {
        let kept = reports.keep(&not_fatal_at(line), Timestamp(i64::from(line)));
        assert!(kept.is_err(), "written before the folder is there");
    }
    let waiting = reports.warning();
    fs::create_dir(&data).expect("the engine makes it");

    reports.hold_run(Timestamp(20)).expect("the run's lock");

    assert_eq!(waiting.as_deref(), Some("1 more not written"));
    let written: Vec<(i64, bool)> = (1..=10).rev().map(|second| (second, false)).collect();
    assert_eq!(fatal_by_time(&reports), written);
    assert_eq!(reports.warning().as_deref(), Some("1 more not written"));
}

/// A run that catches fatal panics keeps at most [`KEPT`] and
/// [`NOT_FATAL_PER_RUN`] of them waiting; past that, each is counted.
#[test]
fn fatal_reports_wait_in_memory_under_their_own_cap() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = Reports::in_data_dir(&dir.path().join("data"));
    let at_most = bw_crash::KEPT + bw_crash::NOT_FATAL_PER_RUN;

    for second in 0..=at_most {
        let at = Timestamp(i64::try_from(second).expect("a few seconds"));
        assert!(
            reports.keep(&report_of(Process::Engine), at).is_err(),
            "written before the folder is there"
        );
    }

    assert_eq!(reports.warning().as_deref(), Some("1 more not written"));
}

/// Links anyone may make on Unix; on Windows making one needs a privilege
/// the tests do not have.
#[cfg(unix)]
mod planted {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;

    use bw_core::time::Timestamp;
    use bw_crash::{Process, Reports};

    use crate::support::{from_an_earlier_run, held, installed, ours, panic_with, report_of};

    fn is_link(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
    }

    #[test]
    fn a_link_planted_at_the_runs_lock_is_never_followed() {
        let dir = tempfile::tempdir().expect("data folder");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let target = elsewhere.path().join("made");
        let crashes = dir.path().join("crashes");
        fs::create_dir(&crashes).expect("folder");
        let lock = crashes.join(format!("run-{}-0.lock", std::process::id()));
        symlink(&target, lock).expect("a planted link");

        let is_held = Reports::in_data_dir(dir.path()).hold_run(Timestamp(0));

        assert!(is_held.is_err());
        assert!(!target.exists(), "made through the link");
    }

    #[test]
    fn a_link_planted_at_a_reports_name_is_never_followed_nor_replaced() {
        let dir = tempfile::tempdir().expect("data folder");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let target = elsewhere.path().join("made");
        let reports = held(dir.path());
        let planted = dir.path().join("crashes").join(ours(1, 0));
        symlink(&target, &planted).expect("a planted link");

        reports
            .keep(&report_of(Process::Engine), Timestamp(1))
            .expect("kept");

        assert!(!target.exists(), "written through the link");
        assert!(is_link(&planted), "the link was replaced");
        assert!(dir.path().join("crashes").join(ours(1, 1)).is_file());
    }

    #[test]
    fn a_link_named_like_an_old_report_is_never_removed() {
        let dir = tempfile::tempdir().expect("data folder");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let theirs = elsewhere.path().join("theirs");
        fs::write(&theirs, "kept").expect("a file elsewhere");
        let crashes = dir.path().join("crashes");
        for second in 20..30 {
            from_an_earlier_run(&crashes, second);
        }
        symlink(&theirs, crashes.join("1-1-0.json")).expect("a planted link");

        let _reports = held(dir.path());

        assert!(is_link(&crashes.join("1-1-0.json")), "the link was removed");
        assert_eq!(fs::read_to_string(&theirs).expect("theirs"), "kept");
    }

    #[test]
    fn a_data_folder_others_can_write_in_gets_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        fs::create_dir(&data).expect("data folder");
        fs::set_permissions(&data, fs::Permissions::from_mode(0o777)).expect("open it");
        let (_reports, switch, _) = installed(&data);
        switch.set(true);

        panic_with("unchecked");

        assert_eq!(fs::read_dir(&data).expect("data folder").count(), 0);
    }
}
