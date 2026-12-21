//! What each notification says (FEATURES F-1.2, §5 "Job list" and "Add
//! dialog"). The body of a failure is the State column's text, as
//! `apps/ui/src/jobs/format.ts` writes it.

use bw_core::api::job::JobView;
use serde::Deserialize;

use super::content::{Action, Content, Effect};
use crate::clipboard::CopiedLink;

/// The State column's detail for each job error kind; any other kind reads as its words.
const ERROR_DETAILS: [(&str, &str); 9] = [
    ("network", "network error"),
    ("http_status", "server error"),
    ("tls", "secure connection failed"),
    ("auth_required", "sign-in required"),
    ("link_expired", "link expired"),
    ("remote_changed", "file changed on the server"),
    ("no_source", "no working source"),
    ("checksum_mismatch", "checksum mismatch"),
    ("storage", "can't write the file"),
];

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
        .iter()
        .find(|(known, _)| *known == kind)
        .map_or_else(|| kind.replace('_', " "), |(_, detail)| (*detail).to_owned());
    if detail.is_empty() {
        "Failed".to_owned()
    } else {
        format!("Failed · {detail}")
    }
}
