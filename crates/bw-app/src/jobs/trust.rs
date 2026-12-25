//! The engine's belief about the wall clock, kept in the store between
//! runs as engine marks, so a restart goes on watching a reading where the
//! last run left it (FEATURES F-3.4).

use std::str::FromStr;

use bw_core::ports::Ageing;
use bw_core::ports::StateWrite;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{
    LastRead, Reading, Stored, StoredAgeing, StoredHighest, StoredPending, TrustedTime, Verdict,
};

use super::Jobs;
use crate::AppError;

/// The trusted time as of the last pass.
const SEEN_SETTING: &str = "history.seen";
/// The highest trusted time ever believed, which no job ages from before.
const HIGHEST_SETTING: &str = "history.highest";
/// A reading ahead of it still watched: see [`StoredPending`]'s text.
const PENDING_SETTING: &str = "history.pending";
/// The ageing starts a hold owes, until written: see [`StoredAgeing`]'s text.
const AGEING_SETTING: &str = "history.ageing";
/// The last wall clock reading the engine took and acted on, which the
/// next start is checked against.
const READ_SETTING: &str = "history.read";

impl Jobs {
    /// A copy of the belief, loaded from the store at its first use, by
    /// one caller at a time, so what the load writes comes before any
    /// write of the belief it starts.
    pub(crate) async fn belief(&self) -> Result<TrustedTime, AppError> {
        if let Some(trust) = self.loaded() {
            return Ok(trust);
        }
        let _loading = self.loading.lock().await;
        if let Some(trust) = self.loaded() {
            return Ok(trust);
        }
        let stored = self.load_belief().await?;
        let trust = TrustedTime::starting_from(stored, self.clock.since_boot());
        *self.belief.lock().expect("trust lock") = Some(trust);
        Ok(trust)
    }

    fn loaded(&self) -> Option<TrustedTime> {
        *self.belief.lock().expect("trust lock")
    }

    /// Takes in the wall clock, read after the last place in the
    /// completion order, stores the belief it leaves, and says what to age
    /// by. The jobs lock is held from the reading to its write, so the
    /// last reading stored is the last one taken.
    pub(crate) async fn observe_time(&self) -> Result<(Verdict, TrustedTime), AppError> {
        let mut trust = self.belief().await?;
        let held = self.hold().await;
        let completions = self.last_completion().await?;
        let now = self.reading();
        let verdict = trust.observe(now, completions);
        *self.belief.lock().expect("trust lock") = Some(trust);
        held.commit(writes(trust.stored(now.at))).await?;
        Ok((verdict, trust))
    }

    /// Reads the wall clock and stores it as the last reading acted on,
    /// before the caller acts on it, under the jobs lock so no later
    /// reading is stored first.
    pub(crate) async fn noted_reading(&self) -> Result<Reading, AppError> {
        let held = self.hold().await;
        let now = self.reading();
        held.commit(vec![read_write(now)]).await?;
        Ok(now)
    }

    /// Notes that what a hold owed, `ageing`, is written in full.
    pub(crate) async fn note_aged(&self, ageing: Ageing) -> Result<(), AppError> {
        let owed = {
            let mut belief = self.belief.lock().expect("trust lock");
            let Some(trust) = belief.as_mut() else {
                return Ok(());
            };
            trust.aged(ageing);
            trust.owed()
        };
        let write = mark_write(AGEING_SETTING, owed.map(|owed| StoredAgeing(owed).to_string()));
        self.commit(vec![write]).await
    }

    /// What the last run stored. A mark that cannot be read is reported in
    /// the engine's log once the load has written what it rebuilds, so a
    /// load that fails reports nothing and the next reports it once.
    /// `history.read` is then taken as a reading the start is behind, as
    /// none would lower the floor the start is checked against, and
    /// `history.highest` is rebuilt; any other is read as none, so the
    /// history waits for a reading watched for an hour.
    async fn load_belief(&self) -> Result<Stored, AppError> {
        let marks = Marks {
            seen: self.read_mark(SEEN_SETTING).await?,
            highest: self.read_mark(HIGHEST_SETTING).await?,
            pending: self.read_mark(PENDING_SETTING).await?,
            ageing: self.read_mark(AGEING_SETTING).await?,
            read: self.read_mark(READ_SETTING).await?,
        };
        let mut stored = marks.stored();
        let rebuilt = if marks.highest.is_unreadable() {
            Some(self.rebuild_highest(&mut stored).await?)
        } else {
            None
        };
        for warning in marks.warnings().into_iter().chain(rebuilt) {
            let _ = self.warnings.send(warning);
        }
        Ok(stored)
    }

    /// Rebuilds an unreadable `history.highest` into `stored` from the
    /// believed times the store still holds, and writes it back before the
    /// belief writes anything; returns the line that says so, which names
    /// the marks by their keys, never what they hold (A-123).
    async fn rebuild_highest(&self, stored: &mut Stored) -> Result<String, AppError> {
        let latest = self.state.latest_ageing_start().await?;
        let rebuilt = stored.rebuilt_highest(latest);
        let value = rebuilt.map(|highest| highest.0.to_string());
        self.state
            .commit(vec![mark_write(HIGHEST_SETTING, value)])
            .await?;
        stored.highest = rebuilt.map_or(StoredHighest::Absent, StoredHighest::At);
        Ok(format!(
            "{HIGHEST_SETTING} does not hold a time; rebuilt as the latest of {SEEN_SETTING}, the time {AGEING_SETTING} holds, and the latest ageing start of a complete job"
        ))
    }

    async fn read_mark<T: FromStr>(&self, key: &str) -> Result<Mark<T>, AppError> {
        let Some(stored) = self.state.setting(key).await? else {
            return Ok(Mark::Absent);
        };
        Ok(stored.parse().map_or(Mark::Unreadable, Mark::Held))
    }
}

/// The marks the last run stored, as the store holds them.
struct Marks {
    seen: Mark<i64>,
    highest: Mark<i64>,
    pending: Mark<StoredPending>,
    ageing: Mark<StoredAgeing>,
    read: Mark<i64>,
}

impl Marks {
    /// The belief they hold; an unreadable `history.highest` is absent
    /// until it is rebuilt.
    fn stored(&self) -> Stored {
        let read = match &self.read {
            Mark::Absent => LastRead::Absent,
            Mark::Held(read) => LastRead::At(Timestamp(*read)),
            Mark::Unreadable => LastRead::Unreadable,
        };
        Stored {
            seen: self.seen.held().map(Timestamp),
            highest: self.highest.held().map_or(StoredHighest::Absent, |highest| {
                StoredHighest::At(Timestamp(highest))
            }),
            pending: self.pending.held(),
            ageing: self.ageing.held().map(|StoredAgeing(ageing)| ageing),
            read,
        }
    }

    /// A line for each mark but `history.highest` that cannot be read,
    /// naming the mark by its key, never what it holds (A-123).
    fn warnings(&self) -> Vec<String> {
        let unreadable = [
            (SEEN_SETTING, "a time", self.seen.is_unreadable()),
            (PENDING_SETTING, "a watched reading", self.pending.is_unreadable()),
            (AGEING_SETTING, "an ageing start", self.ageing.is_unreadable()),
            (READ_SETTING, "a time", self.read.is_unreadable()),
        ];
        let line = |(key, what, is_unreadable): (&str, &str, bool)| {
            is_unreadable.then(|| {
                format!("{key} does not hold {what}; history ages again after an hour of watching the clock")
            })
        };
        unreadable.into_iter().filter_map(line).collect()
    }
}

/// What the store holds under one mark.
enum Mark<T> {
    Absent,
    Held(T),
    /// Text that is not a mark; what it holds is not kept.
    Unreadable,
}

impl<T: Copy> Mark<T> {
    fn held(&self) -> Option<T> {
        match self {
            Self::Held(value) => Some(*value),
            Self::Absent | Self::Unreadable => None,
        }
    }

    fn is_unreadable(&self) -> bool {
        matches!(self, Self::Unreadable)
    }
}

/// The write that stores `now` as the last reading taken and acted on, in
/// the batch of what it stamps, so a crash keeps both or neither.
pub(crate) fn read_write(now: Reading) -> StateWrite {
    mark_write(READ_SETTING, Some(now.wall.0.to_string()))
}

fn writes(stored: Stored) -> Vec<StateWrite> {
    let marks = [
        (SEEN_SETTING, stored.seen.map(|seen| seen.0.to_string())),
        (
            HIGHEST_SETTING,
            stored.highest.time().map(|highest| highest.0.to_string()),
        ),
        (PENDING_SETTING, stored.pending.map(|pending| pending.to_string())),
        (
            AGEING_SETTING,
            stored.ageing.map(|ageing| StoredAgeing(ageing).to_string()),
        ),
        (READ_SETTING, stored.read.time().map(|read| read.0.to_string())),
    ];
    marks
        .into_iter()
        .map(|(key, value)| mark_write(key, value))
        .collect()
}

fn mark_write(key: &str, value: Option<String>) -> StateWrite {
    match value {
        Some(value) => StateWrite::PutSetting {
            key: key.to_owned(),
            value,
        },
        None => StateWrite::DeleteSetting(key.to_owned()),
    }
}
