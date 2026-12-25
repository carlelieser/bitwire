use std::collections::HashMap;

use super::{failed, finished};
use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::notify::content::{Effect, Response};
use bitwire_desktop::notify::wording::{AddedJob, added, copied_links, not_added};
use bw_core::api::job::JobErrorView;
use serde_json::json;

use super::job;

fn link(name: &str, host: &str) -> CopiedLink {
    CopiedLink {
        url: format!("https://{host}/pub/{name}"),
        filename: name.to_owned(),
        host: host.to_owned(),
    }
}

fn show(ids: &[&str]) -> Effect {
    Effect::ShowJobs {
        ids: ids.iter().map(|&id| id.to_owned()).collect(),
    }
}

#[test]
fn a_finished_download_is_named_and_offers_open_and_reveal_for_its_file() {
    let content = finished(&job("disk.iso", "complete"));

    assert_eq!(content.title, "disk.iso finished");
    let buttons: Vec<(&str, &Effect)> = content
        .actions
        .iter()
        .map(|action| (action.label, &action.effect))
        .collect();
    let id = "id-disk.iso".to_owned();
    assert_eq!(
        buttons,
        [
            ("Open", &Effect::OpenJob { id: id.clone() }),
            ("Reveal", &Effect::RevealJob { id })
        ]
    );
    assert_eq!(content.effect, show(&["id-disk.iso"]));
}

fn failed_with(kind: Option<&str>) -> String {
    let mut job = job("a.iso", "failed");
    job.error =
        kind.map(|kind| serde_json::from_value::<JobErrorView>(json!({ "kind": kind })).expect("an error"));
    failed(&job).body
}

#[test]
fn a_failure_says_why_in_the_words_of_the_state_column() {
    let content = failed(&job("a.iso", "failed"));

    assert_eq!(content.title, "a.iso failed");
    assert_eq!(
        content
            .actions
            .iter()
            .map(|action| action.label)
            .collect::<Vec<_>>(),
        ["Show"]
    );
    assert_eq!(
        failed_with(Some("checksum_mismatch")),
        "Failed · checksum mismatch"
    );
    assert_eq!(failed_with(Some("disk_full")), "Failed · disk full");
    assert_eq!(failed_with(None), "Failed");
}

#[test]
fn every_error_kind_reads_as_the_job_list_words_it() {
    let words: HashMap<String, String> =
        serde_json::from_str(include_str!("../../../../ui/src/jobs/errorDetails.json")).expect("a map");

    assert!(words.len() >= 9);
    for (kind, detail) in words {
        assert_eq!(failed_with(Some(&kind)), format!("Failed · {detail}"));
    }
}

#[test]
fn a_failure_with_a_detail_reads_as_its_detail_rather_than_its_kind() {
    let words: HashMap<String, String> =
        serde_json::from_str(include_str!("../../../../ui/src/jobs/failureDetails.json")).expect("a map");
    let mut job = job("a.iso", "failed");

    assert_eq!(words.len(), 14);
    for (detail, words) in words {
        let kind = if detail.contains("sign_in") {
            "auth_required"
        } else if detail.contains("revo") {
            "tls"
        } else {
            "storage"
        };
        let error = json!({ "kind": kind, "detail": detail });
        job.error = Some(serde_json::from_value::<JobErrorView>(error).expect("an error"));
        assert_eq!(failed(&job).body, format!("Failed · {words}"));
    }
}

#[test]
fn a_withdrawn_certificate_reads_as_the_state_column_words_it() {
    let mut job = job("a.iso", "failed");
    let cases = [
        ("revoked_certificate", "Failed · certificate withdrawn"),
        ("revocation_unknown", "Failed · certificate status unknown"),
    ];
    for (detail, body) in cases {
        let error = json!({ "kind": "tls", "detail": detail });
        job.error = Some(serde_json::from_value::<JobErrorView>(error).expect("an error"));
        assert_eq!(failed(&job).body, body);
    }
}

#[test]
fn a_proxy_that_is_not_set_reads_as_proxy_not_set() {
    let mut job = job("a.iso", "failed");
    let error = json!({ "kind": "network", "detail": "proxy_not_set" });
    job.error = Some(serde_json::from_value::<JobErrorView>(error).expect("an error"));

    assert_eq!(failed(&job).body, "Failed · proxy not set");
}

#[test]
fn one_added_download_is_named_several_are_counted_and_show_shows_them_all() {
    let jobs = ["a.iso", "b.iso"].map(|name| AddedJob {
        id: format!("id-{name}"),
        name: name.to_owned(),
    });

    assert_eq!(added(&jobs[..1]).title, "Added a.iso");
    let several = added(&jobs);
    assert_eq!(several.title, "Added 2 downloads");
    assert_eq!(several.actions[0].effect, show(&["id-a.iso", "id-b.iso"]));
}

#[test]
fn a_notice_of_what_was_not_added_is_the_title_and_has_no_button() {
    let notice = "Skipped b.iso: a file has this name.";

    let content = not_added(notice);

    assert_eq!(
        (
            content.title.as_str(),
            content.body.as_str(),
            content.actions.len()
        ),
        (notice, "", 0)
    );
}

#[test]
fn a_copied_link_asks_download_filename_over_its_host() {
    let content = copied_links(&[link("disk.iso", "mirror.example")]);

    assert_eq!(
        (content.title.as_str(), content.body.as_str()),
        ("Download disk.iso?", "mirror.example")
    );
    assert_eq!(
        content
            .actions
            .iter()
            .map(|action| action.label)
            .collect::<Vec<_>>(),
        ["Download"]
    );
}

#[test]
fn several_copied_links_count_themselves_over_each_host_once() {
    let links = [
        link("a.iso", "mirror.example"),
        link("b.iso", "mirror.example"),
        link("c.iso", "other.example"),
    ];

    let content = copied_links(&links);

    assert_eq!(
        (content.title.as_str(), content.body.as_str()),
        ("Download 3 links?", "mirror.example, other.example")
    );
}

#[test]
fn download_and_the_notification_itself_add_every_link_one_per_line() {
    let links = [link("a.iso", "mirror.example"), link("b.iso", "other.example")];
    let content = copied_links(&links);
    let add = Effect::Add {
        text: "https://mirror.example/pub/a.iso\nhttps://other.example/pub/b.iso".to_owned(),
    };

    assert_eq!(
        content.effect_of(&Response::Action("download".to_owned())),
        Some(&add)
    );
    assert_eq!(content.effect_of(&Response::Default), Some(&add));
    assert_eq!(content.effect_of(&Response::Closed), None);
    assert_eq!(content.effect_of(&Response::Action("other".to_owned())), None);
}
