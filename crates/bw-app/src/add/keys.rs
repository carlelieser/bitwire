//! The add keys of `job.add` rows (ARCHITECTURE §9.2): a row whose key a
//! job holds is answered with that job when it is the row that added it,
//! and refused when it is not.

use std::collections::{BTreeMap, HashMap, HashSet};

use bw_core::add_key::{AddKey, Fingerprint, HeldKey, KeyRefusal};
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

use super::{NewJob, fingerprint};
use crate::duplicates::earlier_rows;
use crate::{AppError, Engine};

/// A row's key and its fingerprint.
#[derive(Clone, Debug)]
pub(super) struct Keyed {
    pub key: AddKey,
    pub fingerprint: Fingerprint,
}

/// Each row's key with its fingerprint in an add whose jobs begin as
/// `start` says, in order; refuses a key an earlier row gave.
pub(super) fn keyed(news: &[NewJob], start: AddStart) -> Result<Vec<Option<Keyed>>, AppError> {
    let mut seen = HashSet::new();
    let rows = news.iter().enumerate();
    rows.map(|(row, new)| {
        let Some(key) = &new.key else {
            return Ok(None);
        };
        if !seen.insert(key) {
            let refusal = KeyRefusal::Repeated;
            return Err(AppError::AddKey { row, refusal });
        }
        let fingerprint = fingerprint::of(new, start);
        Ok(Some(Keyed {
            key: key.clone(),
            fingerprint,
        }))
    })
    .collect()
}

impl Engine {
    /// The rows whose key a job holds for the same row, by position, each
    /// with that job; refuses, in row order, a key a job holds for another.
    pub(super) async fn same_adds(
        &self,
        keyed: &[Option<Keyed>],
    ) -> Result<BTreeMap<usize, JobId>, AppError> {
        let keys: Vec<AddKey> = keyed.iter().flatten().map(|keyed| keyed.key.clone()).collect();
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        let held = self.core.shared.jobs.state.held_keys(&keys).await?;
        let held: HashMap<AddKey, HeldKey> = held.into_iter().map(|held| (held.key.clone(), held)).collect();
        let mut same = BTreeMap::new();
        for (row, keyed) in keyed.iter().enumerate() {
            let Some(keyed) = keyed else {
                continue;
            };
            let Some(holder) = held.get(&keyed.key) else {
                continue;
            };
            if holder.fingerprint != keyed.fingerprint {
                let refusal = KeyRefusal::Reused;
                return Err(AppError::AddKey { row, refusal });
            }
            same.insert(row, holder.job);
        }
        Ok(same)
    }

    /// The records a duplicate rule leaves out; `same` holds the rows an
    /// earlier add with the same key answers.
    pub(super) async fn skip_duplicates(
        &self,
        records: &mut Vec<JobRecord>,
        on_duplicate: OnDuplicate,
        same: &BTreeMap<usize, JobId>,
    ) -> Result<Vec<JobRecord>, AppError> {
        if on_duplicate == OnDuplicate::Add {
            return Ok(Vec::new());
        }
        let answered = same.values().copied().collect();
        self.settle_duplicates(records, on_duplicate, &answered).await
    }
}

/// The positions of the rows of `news` whose input an earlier row has, but
/// under `OnDuplicate::Add`. Every row counts, those answered as the same
/// add among them, so a call sent again repeats what it did the first time.
pub(super) fn repeats(news: &[NewJob], on_duplicate: OnDuplicate) -> HashSet<usize> {
    if on_duplicate == OnDuplicate::Add {
        return HashSet::new();
    }
    let earlier = earlier_rows(news.iter().map(|new| &new.job.input));
    let repeats = earlier.iter().enumerate().filter(|(_, row)| row.is_some());
    repeats.map(|(index, _)| index).collect()
}
