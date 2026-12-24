//! `preview_names` for an add of typed rows and rows the probe names, whose
//! link gives another name than the probe: the add claims each row's typed
//! or link name in order, and each plan then names its file from the probe
//! around the other rows. The comparison runs every job through its probe
//! to the name it ends with. No two rows a probe names clash with each
//! other, so the order the probes finish in decides nothing.

use crate::support::names::{POLICIES, Scene, done_to, from_link, named, names, numbered, save, start};
use bw_app::{NewJob, PreviewRow};
use bw_core::api::add::OnDuplicate;
use bw_core::api::names::NamePreview;
use bw_core::path::ConflictPolicy;

/// A row: its link, and its typed name or the name its probe gives.
#[derive(Clone, Copy)]
enum Row {
    Typed(&'static str),
    Probed { link: &'static str, name: &'static str },
}

struct Mixed {
    label: &'static str,
    scene: Scene,
    rows: &'static [Row],
    expected: fn() -> Vec<NamePreview>,
}

impl Row {
    fn job(self) -> NewJob {
        match self {
            Self::Typed(name) => named(name),
            Self::Probed { link, .. } => from_link(link),
        }
    }

    fn preview(self) -> PreviewRow {
        let suggested_name = match self {
            Self::Typed(_) => None,
            Self::Probed { name, .. } => Some(name.to_owned()),
        };
        PreviewRow {
            job: self.job(),
            suggested_name,
            media_type: None,
        }
    }

    fn wanted(self) -> &'static str {
        match self {
            Self::Typed(name) | Self::Probed { name, .. } => name,
        }
    }
}

fn cases() -> Vec<Mixed> {
    let link_name_claimed = Mixed {
        label: "a link's name claimed before its probe renames it",
        scene: Scene::default(),
        rows: &[
            Row::Probed {
                link: "https://example.com/files/report.pdf?t=1",
                name: "Q3.pdf",
            },
            Row::Typed("report.pdf"),
        ],
        expected: || vec![save("Q3.pdf"), numbered("report (1).pdf")],
    };
    let probed_after_typed = Mixed {
        label: "a probed name a later typed row holds",
        scene: Scene::default(),
        rows: &[
            Row::Probed {
                link: "https://example.com/files/download?id=7",
                name: "Y.bin",
            },
            Row::Typed("Y.bin"),
        ],
        expected: || vec![numbered("Y (1).bin"), save("Y.bin")],
    };
    let on_disk = Mixed {
        label: "a probed name a file has, beside a typed row",
        scene: Scene {
            files: &["data.csv"],
            ..Scene::default()
        },
        rows: &[
            Row::Typed("notes.txt"),
            Row::Probed {
                link: "https://example.com/files/export",
                name: "data.csv",
            },
        ],
        expected: || vec![save("notes.txt"), numbered("data (1).csv")],
    };
    vec![link_name_claimed, probed_after_typed, on_disk]
}

/// What the preview said of each row of `case`, and what the add then did.
async fn preview_and_add(case: &Mixed, policy: ConflictPolicy) -> (Vec<NamePreview>, Vec<NamePreview>) {
    let fixture = start(case.scene, policy).await;
    for row in case.rows {
        if let Row::Probed { link, name } = row {
            fixture.protocol.suggest(link, name);
        }
    }
    let rows = case.rows.iter().map(|row| row.preview()).collect();
    let preview = names(fixture.engine.preview_names(rows).await.expect("preview"));
    let adds = case.rows.iter().map(|row| row.job()).collect();
    let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");
    let mut observed = Vec::with_capacity(case.rows.len());
    for (position, row) in case.rows.iter().enumerate() {
        observed.push(done_to(&fixture, &added, (position, row.wanted()), case.scene.files).await);
    }
    (preview, observed)
}

#[tokio::test(start_paused = true)]
async fn rows_the_probe_names_are_settled_as_the_add_and_each_plan_settle_them() {
    for case in cases() {
        let (preview, observed) = preview_and_add(&case, ConflictPolicy::Rename).await;

        assert_eq!(preview, observed, "{}", case.label);
        assert_eq!(preview, (case.expected)(), "{}", case.label);
    }
}

#[tokio::test(start_paused = true)]
async fn the_policy_does_not_change_how_rows_number_around_each_other() {
    let case = &cases()[1];
    for policy in POLICIES {
        let (preview, observed) = preview_and_add(case, policy).await;

        assert_eq!(preview, observed, "under {policy:?}");
    }
}
