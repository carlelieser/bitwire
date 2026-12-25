use std::fmt;
use std::time::Duration;

use bw_core::retention::Retention;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The engine runs for this much monotonic time; its passes and marks
    /// happen as the scheduler fires them.
    Run(Duration),
    /// The machine sleeps for this long with the engine running: the
    /// clock that counts through sleep goes on.
    Sleep(Duration),
    Download,
    RemoveAndUndo(usize),
    /// The engine ends, the machine is off for `off`, and boots again: the
    /// clock that counts through sleep starts from zero.
    Restart {
        ending: Ending,
        off: Duration,
        boot: Boot,
    },
    Clock(Set),
    Policy(Retention),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A stop, which takes in the wall clock.
    Stop,
    /// A crash: the state as last written.
    Crash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boot {
    Kept,
    FlatBattery,
    StoodStill,
    Ahead(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Correct,
    Step(i64),
    Gain(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    pub seen_lag: Option<i64>,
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
    pub fn is_clock_correct(&self) -> bool {
        self.start_error == 0
            && self.steps.iter().all(|step| match step {
                Step::Clock(set) => *set == Set::Correct,
                Step::Restart { boot, .. } => *boot == Boot::Kept,
                _ => true,
            })
    }
}
