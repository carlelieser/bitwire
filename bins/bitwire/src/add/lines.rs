//! Every added id is printed, whatever the result listed; what can't be
//! read says so.

use std::collections::{HashMap, HashSet};

use bw_core::api::add::AddResult;
use bw_core::api::job::JobView;
use bw_core::api::queue::QueueView;

use crate::connect::Session;
use crate::failure::Failure;
use crate::home::Home;
use crate::prefix::short;
use crate::queues;
use crate::units::iec;

use super::read;

pub struct Told {
    pub out: String,
    pub notes: Vec<String>,
}

enum Entry {
    Added(String),
    Skipped(String),
    /// A repeat of an earlier row of the same call, by that row's id.
    Repeat(String),
}

impl Entry {
    fn id(&self) -> &str {
        match self {
            Self::Added(id) | Self::Skipped(id) | Self::Repeat(id) => id,
        }
    }
}

struct Shown<'a> {
    /// None when the engine couldn't say.
    read: Option<HashMap<String, JobView>>,
    /// For a download the read lacks.
    listed: HashMap<&'a str, &'a JobView>,
    queues: Vec<QueueView>,
    home: &'a Home,
}

pub async fn of(session: &mut Session, results: &[AddResult], home: &Home) -> Told {
    let entries: Vec<Entry> = results.iter().flat_map(entries).collect();
    let mut notes = Vec::new();
    if entries.is_empty() {
        return Told {
            out: String::new(),
            notes,
        };
    }
    let wanted: Vec<String> = entries.iter().map(|entry| entry.id().to_owned()).collect();
    let (read, mut failed) = match read::views(session, &wanted).await {
        Ok(read) => (Some(read), None),
        Err(failure) => (None, Some(failure)),
    };
    let queues = match queues::list(session).await {
        Ok(queues) => queues,
        Err(failure) => {
            failed = failed.or(Some(failure));
            Vec::new()
        }
    };
    notes.extend(failed.map(|failure| unread(&failure)));
    notes.extend(unlisted(results));
    let listed = results
        .iter()
        .flat_map(|result| result.jobs.iter().chain(&result.skipped));
    let shown = Shown {
        read,
        listed: listed.map(|job| (job.id.as_str(), job)).collect(),
        queues,
        home,
    };
    let lines: Vec<String> = entries.iter().map(|entry| shown.line(entry)).collect();
    Told {
        out: lines.join("\n"),
        notes,
    }
}

/// In the order of the result's links, then those it left as they were.
fn entries(result: &AddResult) -> Vec<Entry> {
    let mut ids: Vec<String> = if result.ids.is_empty() {
        result.jobs.iter().map(|job| job.id.clone()).collect()
    } else {
        result.ids.clone()
    };
    let mut found: Vec<_> = result.same_add.iter().collect();
    found.sort_by_key(|same| same.index);
    for same in found {
        let at = usize::try_from(same.index).map_or(ids.len(), |index| index.min(ids.len()));
        ids.insert(at, same.id.clone());
    }
    let by_input = ids_by_input(result);
    let mut entries: Vec<Entry> = ids.into_iter().map(Entry::Added).collect();
    let mut repeats: Vec<_> = result.repeats.iter().collect();
    repeats.sort_by_key(|repeat| repeat.index);
    for repeat in repeats {
        let Some(id) = usize::try_from(repeat.of).ok().and_then(|of| by_input.get(&of)) else {
            continue;
        };
        let at = usize::try_from(repeat.index).map_or(entries.len(), |index| index.min(entries.len()));
        entries.insert(at, Entry::Repeat(id.clone()));
    }
    entries.extend(result.skipped.iter().map(|job| Entry::Skipped(job.id.clone())));
    let listed: HashSet<&str> = result.skipped.iter().map(|job| job.id.as_str()).collect();
    entries.extend(
        result
            .skipped_ids
            .iter()
            .filter(|id| !listed.contains(id.as_str()))
            .map(|id| Entry::Skipped(id.clone())),
    );
    entries
}

/// The id each row got, by its place in `inputs`, for rows an id can be
/// read from: `sameAdd` rows, and added rows when no skipped row hides
/// which input was added. A repeat takes its `of` row's id.
fn ids_by_input(result: &AddResult) -> HashMap<usize, String> {
    let mut by_input: HashMap<usize, String> = result
        .same_add
        .iter()
        .filter_map(|same| {
            usize::try_from(same.index)
                .ok()
                .map(|index| (index, same.id.clone()))
        })
        .collect();
    add_added_ids(result, &mut by_input);
    add_repeat_ids(result, &mut by_input);
    by_input
}

/// Added rows take the `inputs` places no other answer claims, in order.
fn add_added_ids(result: &AddResult, by_input: &mut HashMap<usize, String>) {
    if !result.skipped.is_empty() {
        return;
    }
    let taken = taken_indices(result);
    let ids: Vec<&str> = if result.ids.is_empty() {
        result.jobs.iter().map(|job| job.id.as_str()).collect()
    } else {
        result.ids.iter().map(String::as_str).collect()
    };
    let mut index = 0;
    for id in ids {
        while taken.contains(&index) {
            index += 1;
        }
        by_input.insert(index, id.to_owned());
        index += 1;
    }
}

/// The `inputs` places claimed by rows that added no job of their own.
fn taken_indices(result: &AddResult) -> HashSet<usize> {
    let mut taken: HashSet<usize> = HashSet::new();
    taken.extend(
        result
            .same_add
            .iter()
            .filter_map(|row| usize::try_from(row.index).ok()),
    );
    taken.extend(
        result
            .not_added
            .iter()
            .filter_map(|row| usize::try_from(row.index).ok()),
    );
    taken.extend(
        result
            .repeats
            .iter()
            .filter_map(|row| usize::try_from(row.index).ok()),
    );
    taken
}

/// A repeat takes its `of` row's id, in `index` order so a repeat of a
/// repeat resolves through the earlier one.
fn add_repeat_ids(result: &AddResult, by_input: &mut HashMap<usize, String>) {
    let mut repeats: Vec<_> = result.repeats.iter().collect();
    repeats.sort_by_key(|repeat| repeat.index);
    for repeat in repeats {
        let (Ok(index), Ok(of)) = (usize::try_from(repeat.index), usize::try_from(repeat.of)) else {
            continue;
        };
        if let Some(id) = by_input.get(&of).cloned() {
            by_input.insert(index, id);
        }
    }
}

/// A note for the skipped downloads no result listed, which have no id to
/// read.
fn unlisted(results: &[AddResult]) -> Option<String> {
    let count = |len: usize| u64::try_from(len).unwrap_or(u64::MAX);
    let unlisted: u64 = results
        .iter()
        .map(|result| {
            let mut known: HashSet<&str> = result.skipped.iter().map(|job| job.id.as_str()).collect();
            known.extend(result.skipped_ids.iter().map(String::as_str));
            result.skipped_count.saturating_sub(count(known.len()))
        })
        .sum();
    (unlisted > 0).then(|| format!("{unlisted} more were already in downloads, and are not listed."))
}

fn unread(failure: &Failure) -> String {
    format!(
        "The downloads were added, but reading them back failed: {}",
        failure.message
    )
}

impl Shown<'_> {
    fn line(&self, entry: &Entry) -> String {
        let id = entry.id();
        let view = self
            .read
            .as_ref()
            .and_then(|read| read.get(id))
            .or_else(|| self.listed.get(id).copied());
        match entry {
            Entry::Added(_) => self.added(&self.short(id), view),
            Entry::Skipped(_) | Entry::Repeat(_) => {
                let name = view.map_or(id, |job| job.name.as_str());
                format!("Skipped {name} (already {})", self.short(id))
            }
        }
    }

    /// The id as printed: its shortest unique prefix, or all of it when
    /// the engine could not say what that is.
    fn short(&self, id: &str) -> String {
        match &self.read {
            Some(read) => short(id, read.get(id).and_then(|job| job.id_prefix_length)),
            None => id.to_owned(),
        }
    }

    /// An unknown size is left out, and the queue when it is the default one.
    fn added(&self, id: &str, view: Option<&JobView>) -> String {
        let mut line = format!("Added {id}");
        let Some(job) = view else {
            return line;
        };
        line.push_str(&format!("  {}", job.name));
        if let Some(size) = job.total_bytes {
            line.push_str(&format!("  {}", iec(size)));
        }
        if let Some(folder) = &job.directory {
            line.push_str(&format!(" → {}", self.home.shown(folder)));
        }
        let queue = self.queues.iter().find(|queue| queue.id == job.queue);
        if let Some(queue) = queue.filter(|queue| !queue.is_default) {
            line.push_str(&format!("  [{}]", queue.name));
        }
        if job.is_private {
            line.push_str(" [private]");
        }
        line
    }
}
