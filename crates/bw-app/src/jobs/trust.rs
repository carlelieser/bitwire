//! The engine's belief about the wall clock, kept in the store between
//! runs as engine marks, so a restart goes on watching a reading where the
//! last run left it (FEATURES F-3.4).

use std::str::FromStr;

use bw_core::ports::StateWrite;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{Reading, Stored, StoredPending, TrustedTime, Verdict};

use super::Jobs;
use crate::AppError;

/// The trusted time as of the last pass.
const SEEN_SETTING: &str = "history.seen";
/// The highest trusted time ever believed, which no job ages from before.
const HIGHEST_SETTING: &str = "history.highest";
/// A reading ahead of it still watched: see [`StoredPending`]'s text.
const PENDING_SETTING: &str = "history.pending";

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

    /// Takes in the wall clock `now`, stores the belief it leaves, and
    /// says what to age by.
    pub(crate) async fn observe_time(&self, now: Reading) -> Result<(Verdict, TrustedTime), AppError> {
        let mut trust = self.belief().await?;
        let verdict = trust.observe(now);
        *self.belief.lock().expect("trust lock") = Some(trust);
        self.commit(writes(trust.stored(now.at))).await?;
        Ok((verdict, trust))
    }

    /// What the last run stored. A mark that cannot be read is reported in
    /// the engine's log and read as none, which removes less: with no
    /// trusted time the history waits for a reading watched for an hour.
    async fn load_belief(&self) -> Result<Stored, AppError> {
        let seen = self.mark::<i64>(SEEN_SETTING, "a time").await?;
        let highest = self.mark::<i64>(HIGHEST_SETTING, "a time").await?;
        let pending = self
            .mark::<StoredPending>(PENDING_SETTING, "a watched reading")
            .await?;
        Ok(Stored {
            seen: seen.map(Timestamp),
            highest: highest.map(Timestamp),
            pending,
        })
    }

    async fn mark<T: FromStr>(&self, key: &str, what: &str) -> Result<Option<T>, AppError> {
        let Some(stored) = self.state.setting(key).await? else {
            return Ok(None);
        };
        if let Ok(value) = stored.parse() {
            return Ok(Some(value));
        }
        let _ = self.warnings.send(format!(
            "{key} holds {stored:?}, which is not {what}; history ages again after an hour of watching the clock"
        ));
        Ok(None)
    }
}

fn writes(stored: Stored) -> Vec<StateWrite> {
    let marks = [
        (SEEN_SETTING, stored.seen.map(|seen| seen.0.to_string())),
        (
            HIGHEST_SETTING,
            stored.highest.map(|highest| highest.0.to_string()),
        ),
        (PENDING_SETTING, stored.pending.map(|pending| pending.to_string())),
    ];
    marks
        .into_iter()
        .map(|(key, value)| match value {
            Some(value) => StateWrite::PutSetting {
                key: key.to_owned(),
                value,
            },
            None => StateWrite::DeleteSetting(key.to_owned()),
        })
        .collect()
}
