//! The criteria `xtask bench` decides: each figure from a run's ticks, its
//! verdict at the edge of its target, and the line that records it.

use std::time::Duration;

use xtask::measure::sampler::{self, Usage};
use xtask::measure::verdict::{self, Conditions, Tick};

fn tick(seconds: u64, completed: u64, usage: Usage) -> Tick {
    Tick {
        at: Duration::from_secs(seconds),
        completed,
        usage,
    }
}

fn cpu(millis: u64) -> Usage {
    Usage {
        cpu: Duration::from_millis(millis),
        ..Usage::default()
    }
}

/// A 100 s run whose middle minute, 20 s to 80 s, moves `bytes_per_second`
/// and nothing else does.
fn middle_bytes(bytes_per_second: u64) -> Vec<Tick> {
    let bytes = |second: u64| (second.clamp(20, 80) - 20) * bytes_per_second;
    (0..=100)
        .map(|second| tick(second, bytes(second), cpu(0)))
        .collect()
}

/// A 100 s run that spends `millis` of CPU a second in its middle minute,
/// and a whole core outside it.
fn middle_cpu(millis: u64) -> Vec<Tick> {
    let spent = |second: u64| {
        let outside = second.min(20) + second.saturating_sub(80);
        (second.clamp(20, 80) - 20) * millis + outside * 1000
    };
    (0..=100)
        .map(|second| tick(second, second, cpu(spent(second))))
        .collect()
}

/// A measured idle minute that spends `millis` of CPU, with `peak_rss`
/// at its middle tick.
fn idle_minute(millis: u64, peak_rss: u64) -> Vec<Tick> {
    let usage = |second: u64| Usage {
        cpu: Duration::from_millis(second * millis / 60),
        rss: if second == 30 { peak_rss } else { 1_000_000 },
        written: 0,
    };
    (0..=60).map(|second| tick(second, 0, usage(second))).collect()
}

#[test]
fn p1_is_met_at_950_mbit_over_the_middle_minute() {
    let met = verdict::throughput(&middle_bytes(118_750_000)).expect("long enough");
    let missed = verdict::throughput(&middle_bytes(118_749_000)).expect("long enough");

    assert_eq!(met.criterion, "NFR-P1");
    assert_eq!(met.figure, "950.0 Mbit/s over the middle 60 s");
    assert!(met.is_met);
    assert!(!missed.is_met, "{}", missed.figure);
}

#[test]
fn p3_is_met_at_40_percent_of_a_core_over_the_middle_minute() {
    let met = verdict::transfer_cpu(&middle_cpu(400)).expect("long enough");
    let missed = verdict::transfer_cpu(&middle_cpu(401)).expect("long enough");

    assert_eq!(met.criterion, "NFR-P3");
    assert_eq!(met.figure, "40.0% of a core over the middle 60 s");
    assert!(met.is_met);
    assert!(!missed.is_met, "{}", missed.figure);
}

#[test]
fn a_run_shorter_than_the_window_has_no_figure() {
    let short = &middle_bytes(1)[..50];

    assert!(verdict::throughput(short).is_err());
    assert!(verdict::transfer_cpu(short).is_err());
}

#[test]
fn idle_cpu_must_stay_under_a_thousandth_of_a_core() {
    let [met, _] = verdict::idle(&idle_minute(59, 0)).expect("a minute");
    let [missed, _] = verdict::idle(&idle_minute(60, 0)).expect("a minute");

    assert_eq!(met.criterion, "NFR-P4");
    assert_eq!(met.figure, "0.098% of a core over 60 s");
    assert!(met.is_met);
    assert!(!missed.is_met, "{}", missed.figure);
}

#[test]
fn idle_rss_must_peak_under_40_mb() {
    let [_, met] = verdict::idle(&idle_minute(0, 39_999_999)).expect("a minute");
    let [_, missed] = verdict::idle(&idle_minute(0, 40_000_000)).expect("a minute");

    assert_eq!(met.criterion, "NFR-P5");
    assert_eq!(met.figure, "40.0 MB peak (39999999 bytes)");
    assert!(met.is_met);
    assert!(!missed.is_met, "{}", missed.figure);
}

#[test]
fn write_amplification_may_reach_1_01() {
    let met = verdict::amplification(1010, 1000).expect("bytes sent");
    let missed = verdict::amplification(1011, 1000).expect("bytes sent");

    assert_eq!(met.criterion, "NFR-P9");
    assert_eq!(
        met.figure,
        "1.0100 (1010 bytes written by the engine / 1000 sent)"
    );
    assert!(met.is_met);
    assert!(!missed.is_met, "{}", missed.figure);
    assert!(verdict::amplification(5, 0).is_err());
}

#[test]
fn every_result_line_records_its_conditions_and_the_tls_setting() {
    let outcome = verdict::amplification(1000, 1000).expect("bytes sent");
    let conditions = Conditions {
        commit: "abc1234".into(),
        date: "2026-12-25".into(),
        host: "macos aarch64".into(),
        setup: "loopback".into(),
    };

    let line = verdict::line(&outcome, &conditions);

    let expected = "| NFR-P9 | 1.0000 (1000 bytes written by the engine / 1000 sent) | ≤ 1.01 | met \
                    | abc1234 | 2026-12-25 | macos aarch64 \
                    | loopback; engine run with --set tls.insecure_hosts=[\"127.0.0.1\"] |";
    assert_eq!(line, expected);
}

#[test]
fn clock_ticks_become_cpu_time_without_overflow() {
    assert_eq!(sampler::ticks(3, 125, 3), Duration::from_nanos(125));
    assert_eq!(
        sampler::ticks(250, 1_000_000_000, 100),
        Duration::from_millis(2500)
    );
    assert_eq!(sampler::ticks(u64::MAX, 1, 1), Duration::from_nanos(u64::MAX));
}

#[test]
fn proc_files_give_cpu_ticks_resident_pages_and_bytes_written() {
    let stat = "4242 (bit (wired)) S 1 4242 4242 0 -1 4194560 3000 0 0 0 150 25 0 0 20 0 9 0";

    assert_eq!(sampler::proc_cpu_ticks(stat), Some(175));
    assert_eq!(
        sampler::proc_resident_pages("5000 512 300 10 0 900 0\n"),
        Some(512)
    );
    let io = "rchar: 10\nwchar: 20\nread_bytes: 0\nwrite_bytes: 4096\n";
    assert_eq!(sampler::proc_written(io), Some(4096));
    assert_eq!(sampler::proc_written("rchar: 10\n"), None);
}
