//! What the name-preview tests share: the answers, the rows, an engine over
//! a folder set up before the add starts, and what an add did to a row.

use std::sync::Arc;

use bw_app::{AddJob, Added, NewJob, PreviewRow, RowAnswer, Settings};
use bw_core::api::names::NamePreview;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, NameFolding};
use bw_core::ports::{FailureDetail, JobRecord};
use bw_testkit::fakes::MemoryStorage;

use super::{Fixture, GatedProtocol, Setup, URL, folder, settings};

/// The names of a preview whose rows are all named, with no folder kept.
pub fn names(answers: Vec<RowAnswer>) -> Vec<NamePreview> {
    let name = |answer: RowAnswer| {
        assert!(answer.folder_kept.is_none(), "{answer:?}");
        answer.name.expect("named")
    };
    answers.into_iter().map(name).collect()
}

pub const POLICIES: [ConflictPolicy; 4] = [
    ConflictPolicy::Rename,
    ConflictPolicy::Overwrite,
    ConflictPolicy::Skip,
    ConflictPolicy::Fail,
];

pub const CASE_BLIND: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: false,
};

pub fn save(name: &str) -> NamePreview {
    NamePreview::SaveAs {
        name: name.to_owned(),
        numbered: false,
    }
}

pub fn numbered(name: &str) -> NamePreview {
    NamePreview::SaveAs {
        name: name.to_owned(),
        numbered: true,
    }
}

pub fn replace(name: &str) -> NamePreview {
    NamePreview::Replace {
        name: name.to_owned(),
    }
}

pub fn will_fail(policy: ConflictPolicy) -> NamePreview {
    NamePreview::WillFail { policy }
}

pub fn named(name: &str) -> NewJob {
    named_of(URL, name)
}

/// As `named`, for row `position` of an add: its link differs from every
/// other row's, as one add makes one download of a link.
pub fn named_at(position: usize, name: &str) -> NewJob {
    named_of(&format!("{URL}?row={position}"), name)
}

fn named_of(url: &str, name: &str) -> NewJob {
    let add = AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        name: Some(name.to_owned()),
        ..add.into()
    }
}

/// A row of `url` with no typed name, which its probe names.
pub fn from_link(url: &str) -> NewJob {
    NewJob::from(AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    })
}

pub fn row(job: NewJob) -> PreviewRow {
    PreviewRow {
        job,
        suggested_name: None,
        media_type: None,
    }
}

/// The folder and the jobs an add meets.
#[derive(Clone, Copy, Default)]
pub struct Scene {
    pub folding: NameFolding,
    pub files: &'static [&'static str],
    pub folders: &'static [&'static str],
    /// A job added first, held at its start, so it keeps its name.
    pub holder: Option<&'static str>,
    /// `storage.sort_by_category`.
    pub is_sorting: bool,
}

pub async fn start(scene: Scene, conflict: ConflictPolicy) -> Fixture {
    let mut storage = MemoryStorage::default()
        .with_name_folding(scene.folding)
        .with_folder(folder());
    for name in scene.folders {
        storage = storage.with_folder(folder().join(name));
    }
    for name in scene.files {
        storage.put_file(folder().join(name), b"theirs");
    }
    let setup = Setup {
        storage: Arc::new(storage),
        settings: Settings {
            conflict,
            sort_by_category: scene.is_sorting,
            ..settings()
        },
        ..Setup::default()
    };
    let protocol = if scene.holder.is_some() {
        GatedProtocol::held()
    } else {
        GatedProtocol::open()
    };
    let fixture = Fixture::start_with(setup, protocol).await;
    if let Some(holder) = scene.holder {
        fixture.engine.add(named(holder)).await.expect("holder");
    }
    fixture
}

/// What the add did to row `position`, wanting `name`, from the name its
/// job has once its plan named the file, and how that job ended.
pub async fn done_to(fixture: &Fixture, added: &Added, row: (usize, &str), files: &[&str]) -> NamePreview {
    let (position, name) = row;
    if added.not_added.contains(&position) {
        return NamePreview::LeftOut;
    }
    let before = added.not_added.iter().filter(|&&left| left < position).count();
    let job = &added.jobs[position - before];
    let is_named = |job: &JobRecord| job.state.is_terminal() || job.has_ranges.is_some();
    let planned = fixture.wait_for(job.id, is_named).await;
    if planned.name != name {
        return numbered(&planned.name);
    }
    let end = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;
    let is_trashed = files
        .iter()
        .any(|file| fixture.storage.trashed(&folder().join(file)).is_some());
    match (end.state, end.failure_detail()) {
        (State::Complete, _) if is_trashed => replace(name),
        (State::Complete, _) => save(name),
        (_, Some(FailureDetail::ConflictSkip)) => will_fail(ConflictPolicy::Skip),
        (_, Some(FailureDetail::ConflictFail)) => will_fail(ConflictPolicy::Fail),
        (_, Some(FailureDetail::FolderInTheWay)) => NamePreview::FolderInTheWay,
        other => panic!("row {position} ended as {other:?}"),
    }
}
