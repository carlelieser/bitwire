//! The engine's belief about the wall clock, kept in the store between
//! runs as engine marks, so a restart goes on watching a reading where the
//! last run left it (FEATURES F-3.4).

use std::str::FromStr;

use bw_core::ports::StateWrite;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{Reading, Stored, StoredPending, TrustedTime, Verdict};

use crate::{AppError, Engine};

/// The trusted time as of the last pass.
const SEEN_SETTING: &str = "history.seen";
/// The highest trusted time ever believed, which no job ages from before.
const HIGHEST_SETTING: &str = "history.highest";
/// A reading ahead of it still watched: see [`StoredPending`]'s text.
const PENDING_SETTING: &str = "history.pending";

/// A copy of the belief, loaded from the store at its first use.
pub(super) async fn current(engine: &Engine) -> Result<TrustedTime, AppError> {
    let jobs = &engine.core.shared.jobs;
    if let Some(trust) = *jobs.trust.lock().expect("trust lock") {
        return Ok(trust);
    }
    let stored = load(engine).await?;
    let mut trust = jobs.trust.lock().expect("trust lock");
    Ok(*trust.get_or_insert_with(|| TrustedTime::starting_from(stored, jobs.clock.since_boot())))
}

/// Takes in the wall clock now, stores the belief it leaves, and says
/// what to age by.
pub(super) async fn observe(engine: &Engine, now: Reading) -> Result<(Verdict, TrustedTime), AppError> {
    let jobs = &engine.core.shared.jobs;
    let mut trust = current(engine).await?;
    let verdict = trust.observe(now);
    *jobs.trust.lock().expect("trust lock") = Some(trust);
    jobs.commit(writes(trust.stored(now.at))).await?;
    Ok((verdict, trust))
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

/// What the last run stored. A mark that cannot be read is reported in
/// the engine's log and read as none, which removes less: with no trusted
/// time the history waits for a reading watched for an hour.
async fn load(engine: &Engine) -> Result<Stored, AppError> {
    let seen = mark::<i64>(engine, SEEN_SETTING, "a time").await?;
    let highest = mark::<i64>(engine, HIGHEST_SETTING, "a time").await?;
    let pending = mark::<StoredPending>(engine, PENDING_SETTING, "a watched reading").await?;
    Ok(Stored {
        seen: seen.map(Timestamp),
        highest: highest.map(Timestamp),
        pending,
    })
}

async fn mark<T: FromStr>(engine: &Engine, key: &str, what: &str) -> Result<Option<T>, AppError> {
    let Some(stored) = engine.core.shared.jobs.state.setting(key).await? else {
        return Ok(None);
    };
    if let Ok(value) = stored.parse() {
        return Ok(Some(value));
    }
    engine.warn(format!(
        "{key} holds {stored:?}, which is not {what}; history ages again after an hour of watching the clock"
    ));
    Ok(None)
}
