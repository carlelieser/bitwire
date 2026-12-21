//! Which notifications the shell removes from Notification Center, and when
//! (ARCHITECTURE §13). Built and run on every system.

use std::time::Duration;

use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::notify::activation::parts_of;
use bitwire_desktop::notify::center::{Delivered, gone_at_start};
use bitwire_desktop::notify::content::{Content, Kind, Notification};
use bitwire_desktop::notify::notifier::ANSWERABLE;
use bitwire_desktop::notify::wording::{added, copied_links, failed, finished};
use bw_core::api::job::JobView;

use crate::job;

const JOB: &str = "01J9ZQ3W4X5Y6Z7A8B9C0D1E2F";

fn engine_job(name: &str, state: &str) -> JobView {
    JobView {
        id: JOB.to_owned(),
        ..job(name, state)
    }
}

/// A notification shown under the id that ends in `tail`.
fn shown(tail: char, kind: Kind, content: Content) -> Notification {
    Notification {
        id: format!("bitwire-{}", tail.to_string().repeat(32)),
        kind,
        content,
    }
}

fn delivered(notification: &Notification, age: Duration) -> Delivered {
    let arguments = parts_of(notification)
        .into_iter()
        .find(|(part, _)| part == "default")
        .map(|(_, arguments)| arguments);
    Delivered {
        id: notification.id.clone(),
        arguments,
        age,
    }
}

fn link() -> CopiedLink {
    CopiedLink {
        url: "https://a.example/disk.iso".to_owned(),
        filename: "disk.iso".to_owned(),
        host: "a.example".to_owned(),
    }
}

/// A job's notification, one of each other kind, and an old job's, all delivered.
struct Listed {
    job: Delivered,
    old_job: Delivered,
    offer: Delivered,
    added: Delivered,
}

fn listed() -> Listed {
    let job = shown('a', Kind::Finished, finished(&engine_job("a.iso", "complete")));
    let old_job = shown('b', Kind::Failed, failed(&engine_job("b.iso", "failed")));
    let offer = shown('c', Kind::Clipboard, copied_links(&[link()]));
    let added = shown('d', Kind::Added, added(&[]));
    Listed {
        job: delivered(&job, Duration::ZERO),
        old_job: delivered(&old_job, ANSWERABLE),
        offer: delivered(&offer, Duration::ZERO),
        added: delivered(&added, Duration::ZERO),
    }
}

impl Listed {
    fn all(&self) -> Vec<Delivered> {
        vec![
            self.job.clone(),
            self.old_job.clone(),
            self.offer.clone(),
            self.added.clone(),
        ]
    }
}

#[test]
fn the_start_sweep_removes_what_no_later_run_can_answer_but_not_this_runs_own() {
    let listed = listed();
    let this_run = [listed.added.id.clone()];

    let gone = gone_at_start(&listed.all(), &this_run);

    assert_eq!(gone, [listed.old_job.id, listed.offer.id]);
}
