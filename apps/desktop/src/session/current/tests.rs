//! The count is timed by instants the test gives, as the shell's monotonic
//! clock would read them: nothing here reads a clock but for the origin.

use std::time::{Duration, Instant};

use super::{Current, Ended, FAILURES};
use crate::link::{EngineInfo, Failure, Reason};
use crate::session::change::{Change, NotOpen, SessionInfo, StartFailed};

fn refused(cause: &str) -> StartFailed {
    StartFailed {
        failure: Failure {
            cause: cause.to_owned(),
            reason: Reason::Other,
        },
        generation: 1,
        stops: None,
    }
}

fn connected(generation: u64) -> Change {
    let info = EngineInfo {
        engine: "0.1.0".to_owned(),
        api_version: 1,
        data_dir: "/data".into(),
        methods: Vec::new(),
    };
    Change::Connected {
        info: SessionInfo { info, generation },
    }
}

/// A shell's count, and the time on its clock.
struct Shell {
    current: Current,
    origin: Instant,
    elapsed: Duration,
}

impl Shell {
    fn new() -> Self {
        Self {
            current: Current::default(),
            origin: Instant::now(),
            elapsed: Duration::ZERO,
        }
    }

    fn now(&self) -> Instant {
        self.origin + self.elapsed
    }

    fn wait(&mut self, seconds: u64) {
        self.elapsed += Duration::from_secs(seconds);
    }

    fn told(&self, change: &Change) {
        self.current.record(change, self.now());
    }

    /// Session `generation` connects, stays `seconds`, and ends by itself;
    /// the windows are told what it came to.
    fn session(&mut self, generation: u64, seconds: u64) -> Ended {
        self.told(&connected(generation));
        self.wait(seconds);
        let ended = self.current.ended(self.now());
        if ended == Ended::Stopped {
            self.told(&Change::Stopped);
        }
        ended
    }

    fn start_fails(&mut self, cause: &str) -> NotOpen {
        self.current.start_failed(refused(cause))
    }
}

#[test]
fn a_first_start_that_fails_is_start_failed_at_once() {
    let mut shell = Shell::new();

    let told = shell.start_fails("locked");

    assert_eq!(told, NotOpen::Failed(refused("locked")));
}

#[test]
fn once_a_session_ended_the_third_start_in_a_row_to_fail_is_start_failed() {
    let mut shell = Shell::new();
    shell.told(&Change::Stopped);

    let told: Vec<NotOpen> = (1..=FAILURES)
        .map(|start| shell.start_fails(&format!("try {start}")))
        .collect();

    let still_stopped = NotOpen::Stopped { generation: 1 };
    let expected = [
        still_stopped.clone(),
        still_stopped,
        NotOpen::Failed(refused("try 3")),
    ];
    assert_eq!(told, expected);
}

#[test]
fn a_restart_that_fails_after_a_session_ended_is_start_failed_at_once() {
    let mut shell = Shell::new();
    shell.told(&Change::Stopped);
    shell.told(&Change::Restarting);

    let told = shell.start_fails("locked");

    assert_eq!(told, NotOpen::Failed(refused("locked")));
}

#[test]
fn a_window_joining_is_told_start_failed_until_the_engine_connects() {
    let shell = Shell::new();
    shell.told(&Change::Failed(refused("locked")));
    let during = shell.current.failed();
    shell.told(&Change::Restarting);

    assert_eq!((during, shell.current.failed()), (Some(refused("locked")), None));
}

#[test]
fn three_starts_that_each_take_30_s_to_fail_are_start_failed() {
    let mut shell = Shell::new();
    shell.session(1, 61);

    let told: Vec<NotOpen> = (1..=FAILURES)
        .map(|start| {
            shell.wait(30);
            shell.start_fails(&format!("slow {start}"))
        })
        .collect();

    let still_stopped = NotOpen::Stopped { generation: 1 };
    let expected = [
        still_stopped.clone(),
        still_stopped,
        NotOpen::Failed(refused("slow 3")),
    ];
    assert_eq!(told, expected);
}

#[test]
fn three_sessions_that_each_connect_and_end_within_5_s_are_start_failed() {
    let mut shell = Shell::new();

    let ended: Vec<Ended> = (1..=3).map(|generation| shell.session(generation, 5)).collect();

    assert_eq!(ended, [Ended::Stopped, Ended::Stopped, Ended::KeepsStopping]);
}

#[test]
fn a_session_that_lasts_61_s_and_then_ends_restarts_with_the_count_at_0() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.session(2, 5);

    let after_a_run = shell.session(3, 61);
    let ended: Vec<Ended> = (4..=6).map(|generation| shell.session(generation, 5)).collect();

    assert_eq!(after_a_run, Ended::Stopped);
    assert_eq!(ended, [Ended::Stopped, Ended::Stopped, Ended::KeepsStopping]);
}

#[test]
fn a_session_connected_for_60_s_starts_the_count_again_whatever_ends_it() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.session(2, 5);
    shell.told(&connected(3));
    shell.wait(60);

    shell.told(&Change::Stopped);
    let told: Vec<NotOpen> = (1..=FAILURES)
        .map(|start| shell.start_fails(&format!("try {start}")))
        .collect();

    let still_stopped = NotOpen::Stopped { generation: 1 };
    let expected = [
        still_stopped.clone(),
        still_stopped,
        NotOpen::Failed(refused("try 3")),
    ];
    assert_eq!(told, expected);
}

#[test]
fn a_restart_engine_press_does_not_count() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.told(&connected(2));
    shell.wait(5);

    shell.told(&Change::Restarting);
    let ended = shell.session(3, 5);

    assert_eq!(ended, Ended::Stopped);
}

#[test]
fn a_restart_engine_press_does_not_start_the_count_again() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.session(2, 5);

    shell.told(&Change::Restarting);
    let ended = shell.session(3, 5);

    assert_eq!(ended, Ended::KeepsStopping);
}

#[test]
fn a_stop_that_was_asked_for_neither_counts_nor_starts_the_count_again() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.told(&connected(2));
    shell.wait(5);

    shell.told(&Change::Stopped);
    let told = [shell.start_fails("first"), shell.start_fails("second")];

    let still_stopped = NotOpen::Stopped { generation: 1 };
    assert_eq!(told, [still_stopped, NotOpen::Failed(refused("second"))]);
}

#[test]
fn three_failures_in_a_row_mixing_failed_starts_and_early_ends_are_start_failed() {
    let mut shell = Shell::new();
    let first = shell.session(1, 5);
    let second = shell.start_fails("locked");

    let third = shell.session(2, 5);

    assert_eq!(first, Ended::Stopped);
    assert_eq!(second, NotOpen::Stopped { generation: 1 });
    assert_eq!(third, Ended::KeepsStopping);
}

#[test]
fn a_person_starting_the_engine_again_gives_the_start_the_full_count() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.session(2, 5);

    shell.current.start_again();
    let ended: Vec<Ended> = (3..=5).map(|generation| shell.session(generation, 5)).collect();

    assert_eq!(ended, [Ended::Stopped, Ended::Stopped, Ended::KeepsStopping]);
}

#[test]
fn start_failed_shown_does_not_start_the_count_again() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.session(2, 5);
    assert_eq!(shell.session(3, 5), Ended::KeepsStopping);

    shell.told(&Change::Failed(refused("keeps stopping")));
    shell.told(&Change::Restarting);
    let after = shell.session(4, 5);

    assert_eq!(after, Ended::KeepsStopping);
}

#[test]
fn two_early_ends_and_then_a_failed_start_tell_that_starts_refusal() {
    let mut shell = Shell::new();
    shell.session(1, 5);
    shell.session(2, 5);

    let told = shell.start_fails("locked");

    assert_eq!(told, NotOpen::Failed(refused("locked")));
}
