//! What `add` prints: `Added {id}  {name}  {size} → {folder}  [{queue}]`
//! for each download it added, and `Skipped {name} (already {id})` for each
//! it left as it was (FEATURES F-5.2, P-128 item 4). Every added id is
//! printed, whatever the result listed; what can't be read says so.

use std::collections::HashMap;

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

/// The lines, and what to tell on stderr beside them.
pub struct Told {
    pub out: String,
    pub notes: Vec<String>,
}

/// A line to print, by the id of its download.
enum Entry {
    Added(String),
    Skipped(String),
}

impl Entry {
    fn id(&self) -> &str {
        match self {
            Self::Added(id) | Self::Skipped(id) => id,
        }
    }
}

/// What the lines are made of.
struct Shown<'a> {
    /// The downloads as the engine holds them; none when it couldn't say.
    read: Option<HashMap<String, JobView>>,
    /// The views the results listed, for a download the read lacks.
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

/// The downloads a result made, in the order of its links: its ids, and
/// those a row sent again found made, each at its link's place; then those
/// it left as they were.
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
    let skipped = result.skipped.iter().map(|job| Entry::Skipped(job.id.clone()));
    ids.into_iter().map(Entry::Added).chain(skipped).collect()
}

/// A note for the skipped downloads no result listed, which have no id to
/// read.
fn unlisted(results: &[AddResult]) -> Option<String> {
    let count = |len: usize| u64::try_from(len).unwrap_or(u64::MAX);
    let unlisted: u64 = results
        .iter()
        .map(|result| result.skipped_count.saturating_sub(count(result.skipped.len())))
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
            Entry::Skipped(_) => {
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
        line
    }
}
