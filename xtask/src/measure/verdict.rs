//! v0.1's performance criteria (SPEC §6.1) decided from a run's ticks, and
//! the line that records each in `bench/results/v0.1.md`. Each target is
//! compared in whole numbers, so a figure at its edge is decided exactly.

use std::time::Duration;

use super::TLS_SETTING;
use super::sampler::{Usage, core_share};

/// The span the transfer criteria are averaged over, in the middle of a run.
pub const WINDOW: Duration = Duration::from_secs(60);

/// One poll of a run: when, the job's bytes so far, and the engine's totals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    pub at: Duration,
    pub completed: u64,
    pub usage: Usage,
}

/// A criterion's figure from one run, and whether it meets the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub criterion: &'static str,
    pub figure: String,
    pub target: &'static str,
    pub is_met: bool,
}

/// Where and how a run was made, as its result lines record it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conditions {
    pub commit: String,
    pub date: String,
    pub host: String,
    pub setup: String,
}

/// NFR-P1: at least 950 Mbit/s over the middle 60 s.
pub fn throughput(ticks: &[Tick]) -> Result<Outcome, String> {
    let (from, to) = middle(ticks)?;
    let elapsed = to.at - from.at;
    let bits = u128::from(to.completed - from.completed) * 8;
    let rate = bits as f64 / elapsed.as_secs_f64() / 1e6;
    Ok(Outcome {
        criterion: "NFR-P1",
        figure: format!("{rate:.1} Mbit/s over the middle {:.0} s", elapsed.as_secs_f64()),
        target: "≥ 950 Mbit/s",
        is_met: bits * 1_000_000_000 >= 950_000_000 * elapsed.as_nanos(),
    })
}

/// NFR-P3: engine CPU at most 40% of one core over the middle 60 s.
pub fn transfer_cpu(ticks: &[Tick]) -> Result<Outcome, String> {
    let (from, to) = middle(ticks)?;
    let elapsed = to.at - from.at;
    let spent = to.usage.cpu.saturating_sub(from.usage.cpu);
    let share = core_share(&from.usage, &to.usage, elapsed) * 100.0;
    Ok(Outcome {
        criterion: "NFR-P3",
        figure: format!(
            "{share:.1}% of a core over the middle {:.0} s",
            elapsed.as_secs_f64()
        ),
        target: "≤ 40% of one core",
        is_met: spent.as_nanos() * 10 <= elapsed.as_nanos() * 4,
    })
}

/// NFR-P4 and NFR-P5 from the ticks of the measured idle minute: CPU under
/// 0.1% of one core from the first tick to the last, and RSS under 40 MB
/// (10^6 bytes) at every tick.
pub fn idle(ticks: &[Tick]) -> Result<[Outcome; 2], String> {
    let (Some(first), Some(last)) = (ticks.first(), ticks.last()) else {
        return Err("the idle minute has no ticks".into());
    };
    let elapsed = last.at - first.at;
    let spent = last.usage.cpu.saturating_sub(first.usage.cpu);
    let share = core_share(&first.usage, &last.usage, elapsed) * 100.0;
    let peak = ticks.iter().map(|tick| tick.usage.rss).max().unwrap_or_default();
    let cpu = Outcome {
        criterion: "NFR-P4",
        figure: format!("{share:.3}% of a core over {:.0} s", elapsed.as_secs_f64()),
        target: "< 0.1% of one core over 60 s",
        is_met: spent.as_nanos() * 1000 < elapsed.as_nanos(),
    };
    let rss = Outcome {
        criterion: "NFR-P5",
        figure: format!("{:.1} MB peak ({peak} bytes)", peak as f64 / 1e6),
        target: "< 40 MB",
        is_met: peak < 40_000_000,
    };
    Ok([cpu, rss])
}

/// NFR-P9: the engine process's bytes written over the bytes the server
/// sent, at most 1.01. A whole-process figure: it counts the database and
/// the log as well as the file.
pub fn amplification(written: u64, sent: u64) -> Result<Outcome, String> {
    if sent == 0 {
        return Err("the server sent no bytes".into());
    }
    let ratio = written as f64 / sent as f64;
    Ok(Outcome {
        criterion: "NFR-P9",
        figure: format!("{ratio:.4} ({written} bytes written by the engine / {sent} sent)"),
        target: "≤ 1.01",
        is_met: u128::from(written) * 100 <= u128::from(sent) * 101,
    })
}

/// The row of `bench/results/v0.1.md` that records `outcome`.
pub fn line(outcome: &Outcome, conditions: &Conditions) -> String {
    let verdict = if outcome.is_met { "met" } else { "missed" };
    format!(
        "| {} | {} | {} | {verdict} | {} | {} | {} | {}; engine run with --set {TLS_SETTING} |",
        outcome.criterion,
        outcome.figure,
        outcome.target,
        conditions.commit,
        conditions.date,
        conditions.host,
        conditions.setup
    )
}

/// The first tick at or after the middle 60 s of the run opens, and the
/// first at least 60 s after that one.
fn middle(ticks: &[Tick]) -> Result<(Tick, Tick), String> {
    let (Some(first), Some(last)) = (ticks.first(), ticks.last()) else {
        return Err("the run has no ticks".into());
    };
    let span = last.at - first.at;
    let too_short = || {
        format!(
            "the run lasted {:.1} s, under the {} s window",
            span.as_secs_f64(),
            WINDOW.as_secs()
        )
    };
    let slack = span.checked_sub(WINDOW).ok_or_else(too_short)?;
    let opens = first.at + slack / 2;
    let from = ticks.iter().find(|tick| tick.at >= opens).ok_or_else(too_short)?;
    let to = ticks
        .iter()
        .find(|tick| tick.at >= from.at + WINDOW)
        .ok_or_else(too_short)?;
    Ok((*from, *to))
}
