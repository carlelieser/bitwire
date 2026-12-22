//! What each notification says (FEATURES F-1.2, §5 "Job list" and "Add
//! dialog"). The body of a failure is the State column's text, from the
//! words `apps/ui/src/jobs/format.ts` uses.

use std::collections::HashMap;
use std::sync::LazyLock;

use bw_core::api::job::{JobErrorView, JobView};
use serde::Deserialize;

use super::content::{Action, Content, Effect};
use crate::clipboard::CopiedLink;

/// The State column's detail for each job error kind, in the file the job
/// list reads; any other kind reads as its words.
const ERROR_DETAILS_FILE: &str = include_str!("../../../ui/src/jobs/errorDetails.json");

static ERROR_DETAILS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(ERROR_DETAILS_FILE).expect("errorDetails.json maps each error kind to its words")
});

/// The State column's detail for a failure whose detail has words of its
/// own, which come before its kind's.
const FAILURE_DETAILS_FILE: &str = include_str!("../../../ui/src/jobs/failureDetails.json");

static FAILURE_DETAILS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(FAILURE_DETAILS_FILE).expect("failureDetails.json maps failure details to words")
});

/// A job the add window just added.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct AddedJob {
    pub id: String,
    pub name: String,
}

type Button = (&'static str, &'static str);

const OPEN: Button = ("open", "Open");
const REVEAL: Button = ("reveal", "Reveal");
const SHOW: Button = ("show", "Show");
const DOWNLOAD: Button = ("download", "Download");

/// The buttons of each notification, by id and label, in order.
pub const BUTTON_SETS: [&[Button]; 3] = [&[OPEN, REVEAL], &[SHOW], &[DOWNLOAD]];

fn button((id, label): Button, effect: Effect) -> Action {
    Action { id, label, effect }
}

fn show(ids: Vec<String>) -> Effect {
    Effect::ShowJobs { ids }
}

/// "{name} finished", with **Open** and **Reveal**.
pub fn finished(job: &JobView) -> Content {
    Content {
        title: format!("{} finished", job.name),
        body: String::new(),
        actions: vec![
            button(OPEN, Effect::OpenJob { id: job.id.clone() }),
            button(REVEAL, Effect::RevealJob { id: job.id.clone() }),
        ],
        effect: show(vec![job.id.clone()]),
    }
}

/// "{name} failed" over the State column's text, with **Show**.
pub fn failed(job: &JobView) -> Content {
    Content {
        title: format!("{} failed", job.name),
        body: failure_text(job.error.as_ref()),
        actions: vec![button(SHOW, show(vec![job.id.clone()]))],
        effect: show(vec![job.id.clone()]),
    }
}

/// "Added {name}", or "Added {n} downloads", with **Show**. `notice` is the
/// window's own sentence about the add, such as options a skipped duplicate
/// did not take: the body, or the title when no job was added.
pub fn added(jobs: &[AddedJob], notice: Option<&str>) -> Content {
    let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();
    let (title, body) = match (jobs, notice) {
        ([], Some(notice)) => (notice.to_owned(), String::new()),
        ([only], _) => (
            format!("Added {}", only.name),
            notice.unwrap_or_default().to_owned(),
        ),
        _ => (
            format!("Added {} downloads", jobs.len()),
            notice.unwrap_or_default().to_owned(),
        ),
    };
    let actions = if jobs.is_empty() && notice.is_some() {
        vec![]
    } else {
        vec![button(SHOW, show(ids.clone()))]
    };
    Content {
        title,
        body,
        actions,
        effect: show(ids),
    }
}

/// "Download {filename}?" over the host; several links count themselves
/// over their hosts, each once.
pub fn copied_links(links: &[CopiedLink]) -> Content {
    let mut hosts: Vec<&str> = Vec::new();
    for link in links {
        if !hosts.contains(&link.host.as_str()) {
            hosts.push(&link.host);
        }
    }
    let title = match links {
        [only] => format!("Download {}?", only.filename),
        _ => format!("Download {} links?", links.len()),
    };
    let text = links
        .iter()
        .map(|link| link.url.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let add = Effect::Add { text };
    Content {
        title,
        body: hosts.join(", "),
        actions: vec![button(DOWNLOAD, add.clone())],
        effect: add,
    }
}

fn failure_text(error: Option<&JobErrorView>) -> String {
    let kind = error.map(|error| error.kind.as_str()).unwrap_or_default();
    let worded = error
        .and_then(|error| error.detail)
        .and_then(|detail| FAILURE_DETAILS.get(detail.name()))
        .or_else(|| ERROR_DETAILS.get(kind));
    let detail = worded.map_or_else(|| kind.replace('_', " "), Clone::clone);
    if detail.is_empty() {
        "Failed".to_owned()
    } else {
        format!("Failed · {detail}")
    }
}
