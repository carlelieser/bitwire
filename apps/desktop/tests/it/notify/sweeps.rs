//! Which notifications the shell removes from Notification Center, and when
//! (ARCHITECTURE §13). Built and run on every system.

use std::time::Duration;

use super::{failed, finished};
use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::notify::activation::parts_of;
use bitwire_desktop::notify::center::{Delivered, expired, gone_at_quit, gone_at_start, still_listed};
use bitwire_desktop::notify::content::{Content, Kind, Notification};
use bitwire_desktop::notify::notifier::ANSWERABLE;
use bitwire_desktop::notify::wording::{added, copied_links};
use bw_core::api::job::JobView;

use super::job;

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

#[test]
fn quitting_removes_whatever_carries_no_job_however_old() {
    let listed = listed();

    let gone = gone_at_quit(&listed.all());

    assert_eq!(gone, [listed.offer.id, listed.added.id]);
}

#[test]
fn quitting_removes_every_offer_the_center_lists_past_those_the_notifier_remembers() {
    let offers: Vec<Delivered> = (0..150)
        .map(|index| Delivered {
            id: format!("bitwire-{index:032x}"),
            ..listed().offer
        })
        .collect();

    assert_eq!(gone_at_quit(&offers).len(), 150);
}

#[test]
fn a_removal_is_confirmed_once_the_center_no_longer_lists_it() {
    let listed = listed();
    let gone = [listed.offer.id.clone(), listed.added.id.clone()];

    let left = still_listed(&gone, &[listed.job.clone(), listed.added.clone()]);

    assert_eq!(left, [listed.added.id]);
}

#[test]
fn what_was_delivered_24_hours_ago_or_more_can_no_longer_be_answered_and_is_removed() {
    let listed = listed();
    let just_in_time = Delivered {
        age: ANSWERABLE - Duration::from_secs(1),
        ..listed.job.clone()
    };

    assert_eq!(expired(&listed.all()), [listed.old_job.id]);
    assert_eq!(expired(&[just_in_time]), Vec::<String>::new());
}
