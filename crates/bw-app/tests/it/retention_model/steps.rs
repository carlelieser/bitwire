//! What a sequence does to the engine and the machine, step by step.

use std::fmt;
use std::time::Duration;

use bw_core::retention::Retention;

/// One step of a sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The engine runs for this much monotonic time; its passes and marks
    /// happen as the scheduler fires them.
    Run(Duration),
    /// The machine sleeps for this long with the engine running: the
    /// clock that counts through sleep goes on.
    Sleep(Duration),
    /// A download completes now.
    Download,
    /// The person removes the nth listed download and brings it back by Undo.
    RemoveAndUndo(usize),
    /// The engine ends, the machine is off for `off`, and boots again: the
    /// clock that counts through sleep starts from zero.
    Restart {
        ending: Ending,
        off: Duration,
        boot: Boot,
    },
    /// The wall clock is set.
    Clock(Set),
    /// `history.retention` is set.
    Policy(Retention),
}

/// How the engine ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A stop, which takes in the wall clock.
    Stop,
    /// A crash: the state as last written.
    Crash,
}

/// What the wall clock reads as the machine boots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boot {
    /// It kept time while off, and keeps its error.
    Kept,
    /// A flat battery: a fixed date long past.
    FlatBattery,
    /// It stood still: the time it read as the machine went off.
    StoodStill,
    /// These seconds ahead of the true time, whatever it read before.
    Ahead(i64),
}

/// A change of the wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// Put right, and keeping time.
    Correct,
    /// Stepped forward, or back when negative, by these seconds.
    Step(i64),
    /// Gaining these seconds an hour from now; negative loses.
    Gain(i64),
}

/// How a sequence begins: what the store holds and the policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    /// How many seconds before the start `history.seen` reads; `None`
    /// is a first start, with none.
    pub seen_lag: Option<i64>,
    /// How many seconds the wall clock reads off at the first start.
    pub start_error: i64,
    /// How many seconds before the start each complete job stored as an
    /// upgrade leaves it finished: placed in the order, not yet ageing.
    pub stored: Vec<i64>,
    pub policy: Retention,
    pub steps: Vec<Step>,
}

impl fmt::Display for Step {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run(length) => write!(formatter, "run {}s", length.as_secs()),
            Self::Sleep(length) => write!(formatter, "sleep {}s", length.as_secs()),
            Self::Download => formatter.write_str("download"),
            Self::RemoveAndUndo(nth) => write!(formatter, "remove #{nth} and undo"),
            Self::Restart { ending, off, boot } => {
                write!(formatter, "{ending:?}, off {}s, boot {boot:?}", off.as_secs())
            }
            Self::Clock(set) => write!(formatter, "clock {set:?}"),
            Self::Policy(policy) => write!(formatter, "policy {policy}"),
        }
    }
}

impl fmt::Display for Sequence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            formatter,
            "seen lag {:?}, wall off {}s, stored {:?}, policy {}",
            self.seen_lag, self.start_error, self.stored, self.policy
        )?;
        for (index, step) in self.steps.iter().enumerate() {
            writeln!(formatter, "  {index:>3}: {step}")?;
        }
        Ok(())
    }
}

impl Sequence {
    /// Whether the wall clock reads the true time throughout: no step
    /// sets it, and every boot keeps it.
    pub fn is_clock_correct(&self) -> bool {
        self.start_error == 0
            && self.steps.iter().all(|step| match step {
                Step::Clock(set) => *set == Set::Correct,
                Step::Restart { boot, .. } => *boot == Boot::Kept,
                _ => true,
            })
    }
}
