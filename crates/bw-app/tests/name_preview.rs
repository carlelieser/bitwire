//! `preview_names` says what `add_all` then does to each row's name, under
//! every policy and for each kind of clash, because both settle a name with
//! one rule (ARCHITECTURE §9.2). Every file is set up in the fake storage
//! before the add starts, so no order is left to chance.

mod support;

use std::sync::Arc;

use bw_app::{AddJob, Added, NewJob, PreviewRow, Settings};
use bw_core::api::add::OnDuplicate;
use bw_core::api::names::NamePreview;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, NameFolding};
use bw_core::ports::FailureDetail;
use bw_testkit::fakes::MemoryStorage;
use support::{Fixture, GatedProtocol, Setup, URL, folder, settings};

const POLICIES: [ConflictPolicy; 4] = [
    ConflictPolicy::Rename,
    ConflictPolicy::Overwrite,
    ConflictPolicy::Skip,
    ConflictPolicy::Fail,
];

/// One kind of clash, and what the last row's name becomes under each policy.
struct Clash {
    label: &'static str,
    folding: NameFolding,
    files: &'static [&'static str],
    folders: &'static [&'static str],
    /// A job added first, held at its start, so it keeps its name.
    holder: Option<&'static str>,
    rows: &'static [&'static str],
    expected: [NamePreview; 4],
}

fn save(name: &str) -> NamePreview {
    NamePreview::SaveAs {
        name: name.to_owned(),
        numbered: false,
    }
}

fn numbered(name: &str) -> NamePreview {
    NamePreview::SaveAs {
        name: name.to_owned(),
        numbered: true,
    }
}

fn replace(name: &str) -> NamePreview {
    NamePreview::Replace {
        name: name.to_owned(),
    }
}

fn will_fail(policy: ConflictPolicy) -> NamePreview {
    NamePreview::WillFail { policy }
}

const CASE_BLIND: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: false,
};

impl Clash {
    fn new(label: &'static str, rows: &'static [&'static str], expected: [NamePreview; 4]) -> Self {
        Self {
            label,
            folding: NameFolding::default(),
            files: &[],
            folders: &[],
            holder: None,
            rows,
            expected,
        }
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
    all.extend(job_and_folder_clashes());
    all
}

fn file_clashes() -> Vec<Clash> {
    let free = Clash::new(
        "no clash",
        &["free.pdf"],
        std::array::from_fn(|_| save("free.pdf")),
    );
    let on_disk = Clash {
        files: &["report.pdf"],
        ..Clash::new("a file on disk", &["report.pdf"], file_has_it("report"))
    };
    let case_blind = Clash {
        folding: CASE_BLIND,
        files: &["Report.pdf"],
        ..Clash::new(
            "a name equal but for case",
            &["report.pdf"],
            file_has_it("report"),
        )
    };
    vec![free, on_disk, case_blind]
}

fn job_and_folder_clashes() -> Vec<Clash> {
    let numbered_around = |name: &str| std::array::from_fn(|_| numbered(name));
    let held = Clash {
        holder: Some("taken.bin"),
        ..Clash::new(
            "another job's name",
            &["taken.bin"],
            numbered_around("taken (1).bin"),
        )
    };
    let folder = Clash {
        folders: &["docs"],
        ..Clash::new(
            "a folder",
            &["docs"],
            [
                numbered("docs (1)"),
                NamePreview::FolderInTheWay,
                NamePreview::LeftOut,
                will_fail(ConflictPolicy::Fail),
            ],
        )
    };
    let twin = Clash::new(
        "a second row of the add",
        &["twin.bin", "twin.bin"],
        numbered_around("twin (1).bin"),
    );
    vec![held, folder, twin]
}

fn named(name: &str) -> NewJob {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        name: Some(name.to_owned()),
        ..add.into()
    }
}

fn row(job: NewJob) -> PreviewRow {
    PreviewRow {
        job,
        suggested_name: None,
    }
}

async fn start(clash: &Clash, conflict: ConflictPolicy) -> Fixture {
    let mut storage = MemoryStorage::default()
        .with_name_folding(clash.folding)
        .with_folder(folder());
    for name in clash.folders {
        storage = storage.with_folder(folder().join(name));
    }
    for name in clash.files {
        storage.put_file(folder().join(name), b"theirs");
    }
    let setup = Setup {
        storage: Arc::new(storage),
        settings: Settings {
            conflict,
            ..settings()
        },
        ..Setup::default()
    };
    let protocol = if clash.holder.is_some() {
        GatedProtocol::held()
    } else {
        GatedProtocol::open()
    };
    let fixture = Fixture::start_with(setup, protocol).await;
    if let Some(holder) = clash.holder {
        fixture.engine.add(named(holder)).await.expect("holder");
    }
    fixture
}

/// What the add did to row `position`, wanting `name`, from the job it made
/// and how that job ended.
async fn done_to(fixture: &Fixture, added: &Added, row: (usize, &str), files: &[&str]) -> NamePreview {
    let (position, name) = row;
    if added.not_added.contains(&position) {
        return NamePreview::LeftOut;
    }
    let before = added.not_added.iter().filter(|&&left| left < position).count();
    let job = &added.jobs[position - before];
    if job.name != name {
        return numbered(&job.name);
    }
    let end = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;
    let is_trashed = files
        .iter()
        .any(|file| fixture.storage.trashed(&folder().join(file)).is_some());
    match (end.state, end.error_detail) {
        (State::Complete, _) if is_trashed => replace(name),
        (State::Complete, _) => save(name),
        (_, Some(FailureDetail::ConflictSkip)) => will_fail(ConflictPolicy::Skip),
        (_, Some(FailureDetail::ConflictFail)) => will_fail(ConflictPolicy::Fail),
        (_, Some(FailureDetail::FolderInTheWay)) => NamePreview::FolderInTheWay,
        other => panic!("row {position} ended as {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_the_add_then_does() {
    for clash in clashes() {
        for (policy, expected) in POLICIES.into_iter().zip(&clash.expected) {
            let fixture = start(&clash, policy).await;
            let rows = clash.rows.iter().map(|name| row(named(name))).collect();

            let preview = fixture.engine.preview_names(rows).await.expect("preview");
            let adds = clash.rows.iter().map(|name| named(name)).collect();
            let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");

            let context = format!("{} under {policy:?}", clash.label);
            for (position, name) in clash.rows.iter().enumerate() {
                let observed = done_to(&fixture, &added, (position, name), clash.files).await;
                assert_eq!(preview[position], observed, "row {position}, {context}");
            }
            assert_eq!(preview.last(), Some(expected), "last row, {context}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_preview_reserves_nothing_and_changes_nothing() {
    let clash = Clash::new("none", &["free.pdf"], std::array::from_fn(|_| save("free.pdf")));
    let fixture = start(&clash, ConflictPolicy::Rename).await;

    let first = fixture.engine.preview_names(vec![row(named("free.pdf"))]).await;
    let second = fixture.engine.preview_names(vec![row(named("free.pdf"))]).await;
    let jobs = fixture.engine.jobs().await.expect("jobs");
    let job = fixture.engine.add(named("free.pdf")).await.expect("add");

    assert_eq!(first.as_deref().ok(), Some([save("free.pdf")].as_slice()));
    assert_eq!(second.as_deref().ok(), first.as_deref().ok());
    assert!(jobs.is_empty(), "a preview stored a job");
    assert_eq!(job.name, "free.pdf", "a preview left a claim on the name");
}

#[tokio::test(start_paused = true)]
async fn a_row_without_a_typed_name_is_judged_by_the_probed_one_as_the_job_is_after_its_probe() {
    let clash = Clash {
        files: &["file.bin"],
        ..Clash::new("probed name", &[], std::array::from_fn(|_| save("")))
    };
    for (policy, expected) in [
        (ConflictPolicy::Skip, will_fail(ConflictPolicy::Skip)),
        (ConflictPolicy::Fail, will_fail(ConflictPolicy::Fail)),
        (ConflictPolicy::Rename, numbered("file (1).bin")),
    ] {
        let fixture = start(&clash, policy).await;
        let add = || {
            NewJob::from(AddJob {
                input: Locator::parse(URL).expect("URL"),
                directory: None,
                queue: None,
            })
        };
        let probed = PreviewRow {
            job: add(),
            suggested_name: Some("file.bin".to_owned()),
        };

        let preview = fixture.engine.preview_names(vec![probed]).await.expect("preview");
        let job = fixture.engine.add(add()).await.expect("add");
        let added = Added {
            jobs: vec![job],
            ..Added::default()
        };

        let observed = done_to(&fixture, &added, (0, "file.bin"), clash.files).await;
        assert_eq!(preview, std::slice::from_ref(&expected), "under {policy:?}");
        assert_eq!(observed, expected, "under {policy:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_row_with_no_name_to_try_or_a_name_no_add_takes_says_so() {
    let clash = Clash::new("none", &[], std::array::from_fn(|_| save("")));
    let fixture = start(&clash, ConflictPolicy::Rename).await;
    let unnamed = PreviewRow {
        job: NewJob {
            name: None,
            ..named("x")
        },
        suggested_name: None,
    };

    let preview = fixture
        .engine
        .preview_names(vec![unnamed, row(named("a/b.bin"))])
        .await
        .expect("preview");

    assert_eq!(preview, [NamePreview::Unnamed, NamePreview::InvalidName]);
}
