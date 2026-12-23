//! The engine's belief about the wall clock, kept in the store between
//! runs as engine marks, so a restart goes on watching a reading where the
//! last run left it (FEATURES F-3.4).

use std::str::FromStr;

use bw_core::ports::Ageing;
use bw_core::ports::StateWrite;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{
    LastRead, Reading, Stored, StoredAgeing, StoredPending, TrustedTime, Verdict,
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
    /// A copy of the belief, loaded from the store at its first use.
    pub(crate) async fn belief(&self) -> Result<TrustedTime, AppError> {
        if let Some(trust) = *self.belief.lock().expect("trust lock") {
            return Ok(trust);
        }
        let stored = self.load_belief().await?;
        let mut trust = self.belief.lock().expect("trust lock");
        Ok(*trust.get_or_insert_with(|| TrustedTime::starting_from(stored, self.clock.since_boot())))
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
    /// the engine's log. `history.read` is then taken as a reading the
    /// start is behind, as none would lower the floor the start is checked
    /// against; any other is read as none, so the history waits for a
    /// reading watched for an hour.
    async fn load_belief(&self) -> Result<Stored, AppError> {
        let seen = self.mark::<i64>(SEEN_SETTING, "a time").await?;
        let highest = self.mark::<i64>(HIGHEST_SETTING, "a time").await?;
        let pending = self
            .mark::<StoredPending>(PENDING_SETTING, "a watched reading")
            .await?;
        let ageing = self
            .mark::<StoredAgeing>(AGEING_SETTING, "an ageing start")
            .await?;
        let read = match self.mark::<i64>(READ_SETTING, "a time").await? {
            Mark::Absent => LastRead::Absent,
            Mark::Held(read) => LastRead::At(Timestamp(read)),
            Mark::Unreadable => LastRead::Unreadable,
        };
        Ok(Stored {
            seen: seen.held().map(Timestamp),
            highest: highest.held().map(Timestamp),
            pending: pending.held(),
            ageing: ageing.held().map(|StoredAgeing(ageing)| ageing),
            read,
        })
    }

    async fn mark<T: FromStr>(&self, key: &str, what: &str) -> Result<Mark<T>, AppError> {
        let Some(stored) = self.state.setting(key).await? else {
            return Ok(Mark::Absent);
        };
        if let Ok(value) = stored.parse() {
            return Ok(Mark::Held(value));
        }
        let _ = self.warnings.send(format!(
            "{key} holds {stored:?}, which is not {what}; history ages again after an hour of watching the clock"
        ));
        Ok(Mark::Unreadable)
    }
}

/// What the store holds under one mark.
enum Mark<T> {
    Absent,
    Held(T),
    Unreadable,
}

impl<T> Mark<T> {
    fn held(self) -> Option<T> {
        match self {
            Self::Held(value) => Some(value),
            Self::Absent | Self::Unreadable => None,
        }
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
            stored.highest.map(|highest| highest.0.to_string()),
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
