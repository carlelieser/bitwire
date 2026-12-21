//! What each notification says (FEATURES F-1.2, §5 "Job list" and "Add
//! dialog"). The body of a failure is the State column's text, from the
//! words `apps/ui/src/jobs/format.ts` uses.

use std::collections::HashMap;
use std::sync::LazyLock;

use bw_core::api::job::JobView;
use serde::Deserialize;

use super::content::{Action, Content, Effect};
use crate::clipboard::CopiedLink;

/// The State column's detail for each job error kind, in the file the job
/// list reads; any other kind reads as its words.
const ERROR_DETAILS_FILE: &str = include_str!("../../../ui/src/jobs/errorDetails.json");

static ERROR_DETAILS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(ERROR_DETAILS_FILE).expect("errorDetails.json maps each error kind to its words")
});

/// A job the add window just added.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct AddedJob {
    pub id: String,
    pub name: String,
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
            Action {
                id: "open",
                label: "Open",
                effect: Effect::OpenJob { id: job.id.clone() },
            },
            Action {
                id: "reveal",
                label: "Reveal",
                effect: Effect::RevealJob { id: job.id.clone() },
            },
        ],
        effect: show(vec![job.id.clone()]),
    }
}

/// "{name} failed" over the State column's text, with **Show**.
pub fn failed(job: &JobView) -> Content {
    Content {
        title: format!("{} failed", job.name),
        body: failure_text(job.error.as_ref().map(|error| error.kind.as_str())),
        actions: vec![Action {
            id: "show",
            label: "Show",
            effect: show(vec![job.id.clone()]),
        }],
        effect: show(vec![job.id.clone()]),
    }
}

/// "Added {name}", or "Added {n} downloads", with **Show**.
pub fn added(jobs: &[AddedJob]) -> Content {
    let title = match jobs {
        [only] => format!("Added {}", only.name),
        _ => format!("Added {} downloads", jobs.len()),
    };
    let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();
    Content {
        title,
        body: String::new(),
        actions: vec![Action {
            id: "show",
            label: "Show",
            effect: show(ids.clone()),
        }],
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
        actions: vec![Action {
            id: "download",
            label: "Download",
            effect: add.clone(),
        }],
        effect: add,
    }
}

fn failure_text(kind: Option<&str>) -> String {
    let kind = kind.unwrap_or_default();
    let detail = ERROR_DETAILS
        .get(kind)
        .map_or_else(|| kind.replace('_', " "), Clone::clone);
    if detail.is_empty() {
        "Failed".to_owned()
    } else {
        format!("Failed · {detail}")
    }
}
