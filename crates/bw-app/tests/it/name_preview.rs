//! `preview_names` says what `add_all` then does to each row's name, under
//! every policy and for each kind of clash, because both settle a name with
//! one rule (ARCHITECTURE §9.2). Every file is set up in the fake storage
//! before the add starts, so no order is left to chance.

use crate::support::names::{
    CASE_BLIND, POLICIES, Scene, done_to, named, named_at, names, numbered, replace, row, save, start,
    will_fail,
};
use bw_core::api::add::OnDuplicate;
use bw_core::api::names::NamePreview;
use bw_core::path::ConflictPolicy;

/// One kind of clash, and what the last row's name becomes under each policy.
struct Clash {
    label: &'static str,
    scene: Scene,
    rows: &'static [&'static str],
    expected: [NamePreview; 4],
}

impl Clash {
    fn new(label: &'static str, rows: &'static [&'static str], expected: [NamePreview; 4]) -> Self {
        Self {
            label,
            scene: Scene::default(),
            rows,
            expected,
        }
    }

    fn in_scene(self, scene: Scene) -> Self {
        Self { scene, ..self }
    }
}

/// What a file at the name does to a row of it, under each policy.
fn file_has_it(stem: &str) -> [NamePreview; 4] {
    [
        numbered(&format!("{stem} (1).pdf")),
        replace(&format!("{stem}.pdf")),
        NamePreview::LeftOut,
        will_fail(ConflictPolicy::Fail),
    ]
}

fn clashes() -> Vec<Clash> {
    let mut all = file_clashes();
    all.extend(job_clashes());
    all.extend(folder_clashes());
    all
}

fn file_clashes() -> Vec<Clash> {
    let free = Clash::new(
        "no clash",
        &["free.pdf"],
        std::array::from_fn(|_| save("free.pdf")),
    );
    let on_disk = Clash::new("a file on disk", &["report.pdf"], file_has_it("report")).in_scene(Scene {
        files: &["report.pdf"],
        ..Scene::default()
    });
    let case_blind = Clash::new(
        "a name equal but for case",
        &["report.pdf"],
        file_has_it("report"),
    )
    .in_scene(Scene {
        folding: CASE_BLIND,
        files: &["Report.pdf"],
        ..Scene::default()
    });
    vec![free, on_disk, case_blind]
}

fn job_clashes() -> Vec<Clash> {
    let numbered_around = |name: &str| std::array::from_fn(|_| numbered(name));
    let held = Clash::new(
        "another job's name",
        &["taken.bin"],
        numbered_around("taken (1).bin"),
    )
    .in_scene(Scene {
        holder: Some("taken.bin"),
        ..Scene::default()
    });
    let twin = Clash::new(
        "a second row of the add",
        &["twin.bin", "twin.bin"],
        numbered_around("twin (1).bin"),
    );
    vec![held, twin]
}

fn folder_clashes() -> Vec<Clash> {
    let folder = Clash::new(
        "a folder",
        &["docs"],
        [
            numbered("docs (1)"),
            NamePreview::FolderInTheWay,
            NamePreview::LeftOut,
            will_fail(ConflictPolicy::Fail),
        ],
    )
    .in_scene(Scene {
        folders: &["docs"],
        ..Scene::default()
    });
    let folder_but_for_case = Clash::new(
        "a folder equal but for case",
        &["docs"],
        [
            numbered("docs (1)"),
            NamePreview::FolderInTheWay,
            NamePreview::LeftOut,
            will_fail(ConflictPolicy::Fail),
        ],
    )
    .in_scene(Scene {
        folding: CASE_BLIND,
        folders: &["Docs"],
        ..Scene::default()
    });
    vec![folder, folder_but_for_case]
}

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_the_add_then_does() {
    for clash in clashes() {
        for (policy, expected) in POLICIES.into_iter().zip(&clash.expected) {
            let fixture = start(clash.scene, policy).await;
            let rows = clash.rows.iter().map(|name| row(named(name))).collect();

            let preview = names(fixture.engine.preview_names(rows).await.expect("preview"));
            let adds = clash
                .rows
                .iter()
                .enumerate()
                .map(|(at, name)| named_at(at, name))
                .collect();
            let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");

            let context = format!("{} under {policy:?}", clash.label);
            for (position, name) in clash.rows.iter().enumerate() {
                let observed = done_to(&fixture, &added, (position, name), clash.scene.files).await;
                assert_eq!(preview[position], observed, "row {position}, {context}");
            }
            assert_eq!(preview.last(), Some(expected), "last row, {context}");
        }
    }
}
