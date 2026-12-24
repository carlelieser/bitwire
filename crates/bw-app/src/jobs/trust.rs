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
/// How much of a mark's stored text the engine log quotes.
const QUOTED_BYTES: usize = 64;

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
        let rebuilt = match marks.highest.unreadable() {
            Some(text) => Some(self.rebuild_highest(&mut stored, text).await?),
            None => None,
        };
        for warning in marks.warnings().into_iter().chain(rebuilt) {
            let _ = self.warnings.send(warning);
        }
        Ok(stored)
    }

    /// Rebuilds an unreadable `history.highest`, `text`, into `stored` from
    /// the believed times the store still holds, and writes it back before
    /// the belief writes anything; returns the line that says so.
    async fn rebuild_highest(&self, stored: &mut Stored, text: &str) -> Result<String, AppError> {
        let latest = self.state.latest_ageing_start().await?;
        let rebuilt = stored.rebuilt_highest(latest);
        let value = rebuilt.map(|highest| highest.0.to_string());
        self.state
            .commit(vec![mark_write(HIGHEST_SETTING, value)])
            .await?;
        stored.highest = rebuilt.map_or(StoredHighest::Absent, StoredHighest::At);
        let shown = |time: Option<Timestamp>| time.map_or("none".to_owned(), |time| time.0.to_string());
        let ageing = stored.ageing.map(|ageing| ageing.at);
        Ok(format!(
            "{HIGHEST_SETTING} holds {}, which is not a time; rebuilt as {}, the latest of {SEEN_SETTING} ({}), the time {AGEING_SETTING} holds ({}), and the latest ageing start of a complete job ({})",
            quoted(text),
            shown(rebuilt),
            shown(stored.seen),
            shown(ageing),
            shown(latest),
        ))
    }

    async fn read_mark<T: FromStr>(&self, key: &str) -> Result<Mark<T>, AppError> {
        let Some(stored) = self.state.setting(key).await? else {
            return Ok(Mark::Absent);
        };
        Ok(stored.parse().map_or(Mark::Unreadable(stored), Mark::Held))
    }
}

/// Stored text as the engine log quotes it (ARCHITECTURE §12.2): its first
/// [`QUOTED_BYTES`] bytes, cut on a character boundary, and escaped, as a
/// damaged mark can hold any length and any bytes.
pub(super) fn quoted(text: &str) -> String {
    let end = text.floor_char_boundary(QUOTED_BYTES);
    format!("{:?}", &text[..end])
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
            Mark::Unreadable(_) => LastRead::Unreadable,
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

    /// A line for each mark but `history.highest` that cannot be read.
    fn warnings(&self) -> Vec<String> {
        let unreadable = [
            (SEEN_SETTING, "a time", self.seen.unreadable()),
            (PENDING_SETTING, "a watched reading", self.pending.unreadable()),
            (AGEING_SETTING, "an ageing start", self.ageing.unreadable()),
            (READ_SETTING, "a time", self.read.unreadable()),
        ];
        let line = |(key, what, text): (&str, &str, Option<&str>)| {
            text.map(|text| {
                format!(
                    "{key} holds {}, which is not {what}; history ages again after an hour of watching the clock",
                    quoted(text)
                )
            })
        };
        unreadable.into_iter().filter_map(line).collect()
    }
}

/// What the store holds under one mark.
enum Mark<T> {
    Absent,
    Held(T),
    /// The text stored, which is not a mark.
    Unreadable(String),
}

impl<T: Copy> Mark<T> {
    fn held(&self) -> Option<T> {
        match self {
            Self::Held(value) => Some(*value),
            Self::Absent | Self::Unreadable(_) => None,
        }
    }

    fn unreadable(&self) -> Option<&str> {
        match self {
            Self::Unreadable(text) => Some(text),
            Self::Absent | Self::Held(_) => None,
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
