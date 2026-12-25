//! A lower bound on `history.highest`, from the script alone. Before an hour of
//! running time in all runs no hold can have come, so the engine believes
//! `history.seen` as stored plus the running time stored since.

use super::bar::{HOLD, Reading, SLACK};

#[derive(Clone, Debug, Default)]
pub struct Highest {
    seen: Option<i64>,
    run: u32,
    first: Option<u64>,
    carried: u64,
    stored: u64,
    floor: Option<i64>,
    stamps: Vec<Floored>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floored {
    pub place: u64,
    pub ages_from: i64,
    pub floor: Option<i64>,
}

impl Floored {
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

    pub fn floor(&self) -> Option<i64> {
        self.floor
    }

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

/// No job starts to age before the highest time the engine believed, so a clock
/// behind, believed for a while and then set right, never makes the jobs that
/// completed meanwhile look old.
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
