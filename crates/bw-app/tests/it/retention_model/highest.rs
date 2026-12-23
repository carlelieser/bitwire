//! A lower bound on `history.highest`, from the script alone: no job
//! starts to age before the highest time the engine believed (F-3.4), and
//! it believed at least `history.seen` as the script stored it, and that
//! plus the running time of the first run to each reading that feeds its
//! belief before an hour of that run has passed, as no hold comes sooner.

use super::bar::{HOLD, Reading};

#[derive(Clone, Copy, Debug, Default)]
pub struct Highest {
    seen: Option<i64>,
    /// The time since boot of the first run's first reading.
    first: Option<u64>,
    floor: Option<i64>,
}

impl Highest {
    pub fn starting(seen: Option<i64>) -> Self {
        Self {
            seen,
            first: None,
            floor: seen,
        }
    }

    /// Takes in a reading, `is_belief` when the engine's belief takes it in.
    pub fn take(&mut self, reading: Reading, is_belief: bool) {
        if reading.run != 0 {
            return;
        }
        let first = *self.first.get_or_insert(reading.at);
        let ran = reading.at - first;
        let Some(seen) = self.seen.filter(|_| is_belief && ran < HOLD) else {
            return;
        };
        let line = seen + i64::try_from(ran).expect("seconds");
        self.floor = self.floor.max(Some(line));
    }

    /// The time the engine surely believed by the last reading taken.
    pub fn floor(self) -> Option<i64> {
        self.floor
    }
}
