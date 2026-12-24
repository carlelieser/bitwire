//! A lower bound on `history.highest`, from the script alone: no job
//! starts to age before the highest time the engine believed (F-3.4), and
//! that time never falls across restarts. While fewer than an hour of
//! running time has passed in all its runs, no hold can have come, so the
//! engine believes `history.seen` as the script stored it plus the running
//! time it stored since: each run goes on from the last reading the run
//! before stored, at a pass, a mark, or a stop.

use super::bar::{HOLD, Reading, SLACK};

#[derive(Clone, Debug, Default)]
pub struct Highest {
    seen: Option<i64>,
    /// The run the last reading was of.
    run: u32,
    /// The time since boot of this run's first reading.
    first: Option<u64>,
    /// The running time earlier runs stored, to their last stored reading.
    carried: u64,
    /// The running time this run stored, to its last stored reading.
    stored: u64,
    floor: Option<i64>,
    /// Each ageing start as first seen written, with the floor known by
    /// the moment before.
    stamps: Vec<Floored>,
}

/// An ageing start as first seen written, and the floor it is checked against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floored {
    pub place: u64,
    pub ages_from: i64,
    pub floor: Option<i64>,
}

impl Floored {
    /// Whether it starts more than SLACK before its floor.
    pub fn is_early(self) -> bool {
        self.floor.is_some_and(|floor| self.ages_from < floor - SLACK)
    }
}

impl Highest {
    pub fn starting(seen: Option<i64>) -> Self {
        Self {
            seen,
            floor: seen,
            ..Self::default()
        }
    }

    /// Takes in a reading, `is_belief` when the engine's belief takes it
    /// in and stores what it leaves.
    pub fn take(&mut self, reading: Reading, is_belief: bool) {
        if reading.run != self.run {
            self.carried += self.stored;
            self.stored = 0;
            self.first = None;
            self.run = reading.run;
        }
        let first = *self.first.get_or_insert(reading.at);
        if !is_belief {
            return;
        }
        self.stored = reading.at - first;
        let ran = self.carried + self.stored;
        let Some(seen) = self.seen.filter(|_| ran < HOLD) else {
            return;
        };
        let line = seen + i64::try_from(ran).expect("seconds");
        self.floor = self.floor.max(Some(line));
    }

    /// The time the engine surely believed by the last reading taken.
    pub fn floor(&self) -> Option<i64> {
        self.floor
    }

    /// Notes the ageing start of the job at `place`, first seen written,
    /// against `floor`, the floor as of the moment before.
    pub fn stamped(&mut self, place: u64, ages_from: i64, floor: Option<i64>) {
        self.stamps.push(Floored {
            place,
            ages_from,
            floor,
        });
    }

    pub fn into_stamps(self) -> Vec<Floored> {
        self.stamps
    }
}

/// The body's limit (F-3.4): no job starts to age before the highest time
/// the engine believed, so a clock behind, believed for a while and then
/// set right, never makes the jobs that completed meanwhile look old.
pub fn check(stamps: &[Floored]) -> Result<(), String> {
    match stamps.iter().find(|stamp| stamp.is_early()) {
        Some(Floored {
            place,
            ages_from,
            floor: Some(floor),
        }) => Err(format!(
            "job at place {place} ages from {ages_from}, before {floor}, a time the engine believed"
        )),
        _ => Ok(()),
    }
}
