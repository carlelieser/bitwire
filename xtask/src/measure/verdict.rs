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
    /// Why it is not met, when the figure alone does not say.
    pub note: Option<&'static str>,
}

/// Where and how a run was made, as its result lines record it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conditions {
    pub commit: String,
    pub engine: String,
    pub date: String,
    pub host: String,
    pub setup: String,
}

/// The rate in the window `from` to `to`: whole bits, and the time they took.
fn window_bits(from: &Tick, to: &Tick) -> (u128, Duration) {
    let bits = u128::from(to.completed.saturating_sub(from.completed)) * 8;
    (bits, to.at - from.at)
}

fn mbit_per_second(bits: u128, elapsed: Duration) -> f64 {
    bits as f64 / elapsed.as_secs_f64() / 1e6
}

/// SPEC §6.1's rate: at least 950 Mbit/s.
fn is_at_rate(bits: u128, elapsed: Duration) -> bool {
    bits * 1_000_000_000 >= 950_000_000 * elapsed.as_nanos()
}

/// NFR-P1: at least 950 Mbit/s over the middle 60 s.
pub fn throughput(ticks: &[Tick]) -> Result<Outcome, String> {
    let (from, to) = middle(ticks)?;
    let (bits, elapsed) = window_bits(&from, &to);
    Ok(Outcome {
        criterion: "NFR-P1",
        figure: format!(
            "{:.1} Mbit/s over the middle {:.0} s",
            mbit_per_second(bits, elapsed),
            elapsed.as_secs_f64()
        ),
        target: "≥ 950 Mbit/s",
        is_met: is_at_rate(bits, elapsed),
        note: None,
    })
}

/// NFR-P3: engine CPU at most 40% of one core over the middle 60 s, while
/// the same window moves at P1's rate: "at 1 Gbit/s" (SPEC §6.1).
pub fn transfer_cpu(ticks: &[Tick]) -> Result<Outcome, String> {
    let (from, to) = middle(ticks)?;
    let (bits, elapsed) = window_bits(&from, &to);
    let spent = to.usage.cpu.saturating_sub(from.usage.cpu);
    let share = core_share(&from.usage, &to.usage, elapsed) * 100.0;
    let is_rate_held = is_at_rate(bits, elapsed);
    Ok(Outcome {
        criterion: "NFR-P3",
        figure: format!(
            "{share:.1}% of a core at {:.1} Mbit/s over the middle {:.0} s",
            mbit_per_second(bits, elapsed),
            elapsed.as_secs_f64()
        ),
        target: "≤ 40% of one core at ≥ 950 Mbit/s",
        is_met: is_rate_held && spent.as_nanos() * 10 <= elapsed.as_nanos() * 4,
        note: (!is_rate_held).then_some("not at rate"),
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
        note: None,
    };
    let rss = Outcome {
        criterion: "NFR-P5",
        figure: format!("{:.1} MB peak ({peak} bytes)", peak as f64 / 1e6),
        target: "< 40 MB",
        is_met: peak < 40_000_000,
        note: None,
    };
    Ok([cpu, rss])
}

/// NFR-P9: the engine process's bytes written over the bytes the server
/// sent, at most 1.01 and not under 1: a run that wrote less than it was
/// sent measured nothing real. A whole-process figure: it counts the
/// database and the log as well as the file.
pub fn amplification(written: u64, sent: u64) -> Result<Outcome, String> {
    if sent == 0 {
        return Err("the server sent no bytes".into());
    }
    let ratio = written as f64 / sent as f64;
    Ok(Outcome {
        criterion: "NFR-P9",
        figure: format!("{ratio:.4} ({written} bytes written by the engine / {sent} sent)"),
        target: "≤ 1.01",
        is_met: written >= sent && u128::from(written) * 100 <= u128::from(sent) * 101,
        note: (written < sent).then_some("fewer bytes written than sent"),
    })
}

/// The row of `bench/results/v0.1.md` that records `outcome`.
pub fn line(outcome: &Outcome, conditions: &Conditions) -> String {
    let verdict = match (outcome.is_met, outcome.note) {
        (true, _) => "met".to_owned(),
        (false, Some(why)) => format!("not met: {why}"),
        (false, None) => "not met".to_owned(),
    };
    format!(
        "| {} | {} | {} | {verdict} | {} | {} | {} | {} | {}; engine run with --set {TLS_SETTING} |",
        outcome.criterion,
        outcome.figure,
        outcome.target,
        conditions.commit,
        conditions.engine,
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
