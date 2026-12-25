//! What each notification says. A failure's body is the State column's
//! text, from the words `apps/ui/src/jobs/format.ts` uses.

use std::collections::HashMap;
use std::sync::LazyLock;

use bw_core::api::job::JobErrorView;
use serde::Deserialize;

use super::content::{Action, Content, Effect};
use crate::clipboard::CopiedLink;

/// The same file the job list reads; a kind missing from it reads as its words.
const ERROR_DETAILS_FILE: &str = include_str!("../../../ui/src/jobs/errorDetails.json");

static ERROR_DETAILS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(ERROR_DETAILS_FILE).expect("errorDetails.json maps each error kind to its words")
});

/// A failure's own detail words come before its kind's.
const FAILURE_DETAILS_FILE: &str = include_str!("../../../ui/src/jobs/failureDetails.json");

static FAILURE_DETAILS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(FAILURE_DETAILS_FILE).expect("failureDetails.json maps failure details to words")
});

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

pub const BUTTON_SETS: [&[Button]; 3] = [&[OPEN, REVEAL], &[SHOW], &[DOWNLOAD]];

fn button((id, label): Button, effect: Effect) -> Action {
    Action { id, label, effect }
}

fn show(ids: Vec<String>) -> Effect {
    Effect::ShowJobs { ids }
}

pub fn finished(id: &str, name: &str) -> Content {
    Content {
        title: format!("{name} finished"),
        body: String::new(),
        actions: vec![
            button(OPEN, Effect::OpenJob { id: id.to_owned() }),
            button(REVEAL, Effect::RevealJob { id: id.to_owned() }),
        ],
        effect: show(vec![id.to_owned()]),
    }
}

pub fn failed(id: &str, name: &str, error: Option<&JobErrorView>) -> Content {
    Content {
        title: format!("{name} failed"),
        body: failure_text(error),
        actions: vec![button(SHOW, show(vec![id.to_owned()]))],
        effect: show(vec![id.to_owned()]),
    }
}

pub fn added(jobs: &[AddedJob]) -> Content {
    let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();
    let title = match jobs {
        [only] => format!("Added {}", only.name),
        _ => format!("Added {} downloads", jobs.len()),
    };
    Content {
        title,
        body: String::new(),
        actions: vec![button(SHOW, show(ids.clone()))],
        effect: show(ids),
    }
}

/// The window's own sentence about what an add left out; no button, since nothing was made to show.
pub fn not_added(notice: &str) -> Content {
    Content {
        title: notice.to_owned(),
        body: String::new(),
        actions: vec![],
        effect: show(vec![]),
    }
}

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
