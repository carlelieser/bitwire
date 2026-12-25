//! Links beneath a torrent job's folder (A-67, A-70): no part opens
//! through one, wherever it points, so a link inside the folder can never
//! lead into another job's file or make two of the torrent's paths one;
//! a root swapped for a link between runs stops it on resume; a link at
//! a skipped file's part is left alone, where one at a wanted file's part
//! stops the resume (A-113); and a removal leaves a link planted at a
//! part's name, removing the rest.

use bw_app::{Data, NewTorrent, Removal, TorrentSource};
use bw_core::ids::ResourceId;
use bw_core::job::{JobErrorKind, State};
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{FailureDetail, ResourceRecord, StatePort, StateWrite, StorageErrorKind, StoragePort};
use bw_core::torrent::FilePriority;
use bw_testkit::fakes::Script;
use bw_testkit::torrent::{TorrentBuilder, Version};

use crate::support::swarm::{SwarmFixture, is_paused, part_of, placed, slow, two_files};
use crate::support::{Setup, settings};

const THEIRS: &[u8] = b"another job's file";

async fn under(conflict: ConflictPolicy) -> SwarmFixture {
    let setup = Setup {
        settings: bw_app::Settings {
            conflict,
            ..settings()
        },
        ..Setup::default()
    };
    SwarmFixture::start_with(setup, Default::default()).await
}

fn bytes(seed: u8) -> Vec<u8> {
    (0..20_000_u32).map(|index| (index % 251) as u8 ^ seed).collect()
}

fn failed_kind(state: State) -> Option<JobErrorKind> {
    match state {
        State::Failed(failure) => Some(failure.kind),
        _ => None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_link_inside_the_folder_never_reaches_another_jobs_file() {
    let fixture = under(ConflictPolicy::Overwrite).await;
    fixture.storage.put_folder(placed("album"));
    fixture.storage.put_file(placed("Other/a.bin"), THEIRS);
    fixture.storage.put_link(placed("album/disc"), "../Other");
    let builder = TorrentBuilder::new("album", Version::V1).file(&["disc", "a.bin"], bytes(1));
    let seeded = fixture.seed(&builder, &[bytes(1)], Script::default());

    let job = fixture.add(TorrentSource::File(seeded)).await;
    let ended = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    assert_eq!(failed_kind(ended.state), Some(JobErrorKind::Storage), "{ended:?}");
    assert_eq!(
        fixture.storage.file(&placed("Other/a.bin")).as_deref(),
        Some(THEIRS)
    );
    assert_eq!(fixture.storage.trashed(&placed("Other/a.bin")), None);
    assert_eq!(part_of(&fixture.storage, "Other/a.bin").await, None);
    assert_eq!(fixture.swarm.told(job.id).joins, 0);
}

#[tokio::test(start_paused = true)]
async fn a_link_between_two_of_its_folders_never_makes_them_one_part() {
    let fixture = under(ConflictPolicy::Overwrite).await;
    fixture.storage.put_folder(placed("album/x"));
    fixture.storage.put_link(placed("album/y"), "x");
    let builder = TorrentBuilder::new("album", Version::V1)
        .file(&["x", "f.bin"], bytes(2))
        .file(&["y", "f.bin"], bytes(3));
    let seeded = fixture.seed(&builder, &[bytes(2), bytes(3)], Script::default());

    let job = fixture.add(TorrentSource::File(seeded)).await;
    let ended = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    assert_eq!(failed_kind(ended.state), Some(JobErrorKind::Storage), "{ended:?}");
    assert_eq!(
        fixture.swarm.told(job.id).joins,
        0,
        "it fetched into one part for two paths"
    );
    assert_eq!(fixture.storage.file(&placed("album/x/f.bin")), None);
}

#[tokio::test(start_paused = true)]
async fn a_root_swapped_for_a_link_between_runs_stops_it_on_resume() {
    let fixture = SwarmFixture::start_with(
        Setup {
            settings: slow(),
            ..Setup::default()
        },
        Default::default(),
    )
    .await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(3),
        ..Script::default()
    };
    let seeded = fixture.seed(&builder, &contents, script);
    let job = fixture.add(TorrentSource::File(seeded)).await;
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;
    fixture.engine.pause(job.id).await.expect("pause");
    fixture.wait_for(job.id, |job| is_paused(job.state)).await;
    fixture.storage.put_link(placed("album"), placed("Other"));

    fixture.engine.resume(job.id).await.expect("resume");
    let ended = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    assert_eq!(
        failed_kind(ended.state),
        Some(JobErrorKind::FileExists),
        "{ended:?}"
    );
    assert_eq!(ended.failure_detail(), Some(FailureDetail::FileInTheWay));
}

#[tokio::test(start_paused = true)]
async fn a_removal_keeps_a_link_at_one_part_and_removes_the_rest() {
    let (fixture, job) = paused_part_way(None, 3).await;
    // The first part, so a removal that stops at it leaves the second.
    let part = TargetPath::new(placed("album/a.bin"))
        .expect("absolute")
        .part_path();
    fixture.storage.put_link(&part, placed("Other/a.bin"));

    let removed = fixture
        .engine
        .remove_jobs(&[job.id], keep())
        .await
        .expect("remove");

    assert_eq!(removed.jobs.done, [job.id]);
    assert_eq!(removed.data_kept, [(job.id, StorageErrorKind::PermissionDenied)]);
    assert_eq!(
        part_of(&fixture.storage, "album/b.bin").await,
        None,
        "the rest stayed"
    );
    assert!(fixture.storage.has_link(&part), "the planted link went");
    let outside = TargetPath::new(placed("Other/a.bin")).expect("absolute");
    assert_eq!(fixture.storage.part_size(&outside).await, Ok(None));
}

#[tokio::test(start_paused = true)]
async fn removing_a_named_unfinished_torrent_opens_no_part_by_its_name() {
    let (fixture, job) = paused_part_way(None, 3).await;
    let named = ResourceRecord {
        id: ResourceId::from_parts(1, 7),
        job: job.id,
        name: job.name.clone(),
        size: None,
        validator: None,
    };
    let write = StateWrite::PutResource(named);
    fixture
        .state
        .commit(vec![write])
        .await
        .expect("a chosen name's resource");
    let at_name = TargetPath::new(placed("album")).expect("absolute").part_path();
    fixture.storage.put_link(&at_name, placed("Other/album"));

    fixture
        .engine
        .remove_jobs(&[job.id], keep())
        .await
        .expect("remove");

    let by_name = fixture
        .storage
        .ops()
        .into_iter()
        .find(|op| op.path == placed("album") && op.operation != "remove_dir_if_empty");
    assert_eq!(
        by_name.map(|op| op.operation),
        None,
        "a part was opened by the job's name"
    );
    assert_eq!(part_of(&fixture.storage, "album/a.bin").await, None);
}

/// Keeps what finished; removes the rest.
fn keep() -> Removal {
    Removal {
        data: Data::KeepFinished,
        ..Removal::default()
    }
}

/// A torrent of two files at `priorities`, paused once its session failed
/// after `pieces` verified pieces.
async fn paused_part_way(
    priorities: Option<Vec<FilePriority>>,
    pieces: u32,
) -> (SwarmFixture, bw_core::ports::JobRecord) {
    let setup = Setup {
        settings: slow(),
        ..Setup::default()
    };
    let fixture = SwarmFixture::start_with(setup, Default::default()).await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(pieces),
        ..Script::default()
    };
    let seeded = fixture.seed(&builder, &contents, script);
    let new = NewTorrent {
        priorities,
        ..NewTorrent::new(TorrentSource::File(seeded))
    };
    let job = fixture.add_new(new).await;
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;
    fixture.engine.pause(job.id).await.expect("pause");
    fixture.wait_for(job.id, |job| is_paused(job.state)).await;
    (fixture, job)
}

/// [`paused_part_way`] with the second file skipped, and a link at the
/// part of the file at `linked` pointing to another job's file; the job
/// and that link.
async fn paused_with_a_link(linked: &str) -> (SwarmFixture, bw_core::ports::JobRecord, std::path::PathBuf) {
    let skipped = vec![FilePriority::Normal, FilePriority::Skip];
    let (fixture, job) = paused_part_way(Some(skipped), 1).await;
    fixture.storage.put_file(placed("Other/b.bin"), THEIRS);
    let part = TargetPath::new(placed(linked)).expect("absolute").part_path();
    fixture.storage.put_link(&part, placed("Other/b.bin"));
    (fixture, job, part)
}

#[tokio::test(start_paused = true)]
async fn a_link_at_a_skipped_files_part_is_left_alone_and_the_torrent_resumes() {
    let (fixture, job, link) = paused_with_a_link("album/b.bin").await;

    fixture.engine.resume(job.id).await.expect("resume");
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;

    assert_eq!(fixture.swarm.told(job.id).joins, 2, "it joined its swarm again");
    assert!(fixture.storage.has_link(&link), "the link went");
    assert_eq!(
        fixture.storage.file(&placed("Other/b.bin")).as_deref(),
        Some(THEIRS)
    );
    let removed = fixture
        .engine
        .remove_jobs(&[job.id], keep())
        .await
        .expect("remove");
    assert_eq!(removed.data_kept, [(job.id, StorageErrorKind::PermissionDenied)]);
    assert!(fixture.storage.has_link(&link), "a removal took the link");
    assert_eq!(
        fixture.storage.file(&placed("Other/b.bin")).as_deref(),
        Some(THEIRS)
    );
    assert_eq!(fixture.storage.trashed(&placed("Other/b.bin")), None);
    assert_eq!(
        part_of(&fixture.storage, "album/a.bin").await,
        None,
        "the rest stayed"
    );
}

#[tokio::test(start_paused = true)]
async fn the_same_link_at_a_wanted_files_part_stops_the_resume() {
    let (fixture, job, link) = paused_with_a_link("album/a.bin").await;

    fixture.engine.resume(job.id).await.expect("resume");
    let ended = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    assert_eq!(failed_kind(ended.state), Some(JobErrorKind::Storage), "{ended:?}");
    assert_eq!(fixture.swarm.told(job.id).joins, 1, "it wrote through the link");
    assert!(fixture.storage.has_link(&link));
    assert_eq!(
        fixture.storage.file(&placed("Other/b.bin")).as_deref(),
        Some(THEIRS)
    );
}
