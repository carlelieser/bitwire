//! What is already at a torrent job's folder name when it first runs
//! (ARCHITECTURE §7.5): a link or a file stops it under every policy, a
//! folder is kept, failed on, numbered around, or written into as the
//! policy says; and no part opens through a link below the job's folder.

use std::path::PathBuf;

use bw_app::{Settings, TorrentSource};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{FailureDetail, JobRecord, StoragePort};
use bw_testkit::fakes::Script;
use bw_testkit::torrent::{TorrentBuilder, Version};

use crate::support::swarm::{SwarmFixture, placed, two_files};
use crate::support::{Setup, settings};

const POLICIES: [ConflictPolicy; 4] = [
    ConflictPolicy::Skip,
    ConflictPolicy::Fail,
    ConflictPolicy::Rename,
    ConflictPolicy::Overwrite,
];

const THEIRS: &[u8] = b"someone else's file";

/// A folder outside the job's, where no test may see a byte written.
fn elsewhere() -> PathBuf {
    std::env::temp_dir().join("bitwire-elsewhere")
}

/// An engine under `conflict` with its queue held.
async fn under(conflict: ConflictPolicy) -> SwarmFixture {
    let setup = Setup {
        settings: Settings {
            conflict,
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = SwarmFixture::start_with(setup, Default::default()).await;
    fixture.hold_queue().await;
    fixture
}

async fn add(fixture: &SwarmFixture, builder: &TorrentBuilder, contents: &[Vec<u8>]) -> JobRecord {
    let bytes = fixture.seed(builder, contents, Script::default());
    fixture.add(TorrentSource::File(bytes)).await
}

/// Lets the queue run and waits for `job` to end.
async fn run(fixture: &SwarmFixture, job: &JobRecord) -> JobRecord {
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("queue runs");
    fixture.wait_for(job.id, |job| job.state.is_terminal()).await
}

fn file_exists() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::FileExists,
        failed_step: None,
    })
}

#[tokio::test(start_paused = true)]
async fn a_link_or_a_file_at_the_folder_name_stops_it_under_every_policy() {
    for policy in POLICIES {
        for is_link in [true, false] {
            let fixture = under(policy).await;
            let (builder, contents) = two_files(Version::V1);
            let job = add(&fixture, &builder, &contents).await;
            if is_link {
                fixture.storage.put_link(placed("album"), elsewhere());
            } else {
                fixture.storage.put_file(placed("album"), THEIRS);
            }

            let ended = run(&fixture, &job).await;

            let what = if is_link { "a link" } else { "a file" };
            assert_eq!(ended.state, file_exists(), "{what} under {policy:?}");
            let detail = Some(FailureDetail::FileInTheWay);
            assert_eq!(ended.failure_detail(), detail, "{what} under {policy:?}");
            assert_eq!(ended.name, "album", "{what} under {policy:?} was numbered around");
            assert_eq!(fixture.swarm.told(job.id).joins, 0, "{what} under {policy:?}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn fail_stops_at_a_folder_already_there() {
    let fixture = under(ConflictPolicy::Fail).await;
    fixture.storage.put_folder(placed("album"));
    let (builder, contents) = two_files(Version::V1);
    let job = add(&fixture, &builder, &contents).await;

    let ended = run(&fixture, &job).await;

    assert_eq!(ended.state, file_exists());
    assert_eq!(ended.failure_detail(), Some(FailureDetail::ConflictFail));
    assert_eq!(
        fixture.swarm.told(job.id).joins,
        0,
        "it fetched for a folder it keeps"
    );
}

#[tokio::test(start_paused = true)]
async fn skip_keeps_a_folder_already_there() {
    let fixture = under(ConflictPolicy::Skip).await;
    let (builder, contents) = two_files(Version::V1);
    let job = add(&fixture, &builder, &contents).await;
    fixture.storage.put_folder(placed("album"));

    let ended = run(&fixture, &job).await;

    assert_eq!(ended.state, file_exists());
    assert_eq!(ended.failure_detail(), Some(FailureDetail::ConflictSkip));
    assert_eq!(
        fixture.swarm.told(job.id).joins,
        0,
        "it fetched for a folder it keeps"
    );
}

#[tokio::test(start_paused = true)]
async fn rename_numbers_around_a_folder_already_there() {
    let fixture = under(ConflictPolicy::Rename).await;
    let (builder, contents) = two_files(Version::V1);
    let job = add(&fixture, &builder, &contents).await;
    fixture.storage.put_folder(placed("album"));

    let ended = run(&fixture, &job).await;

    assert_eq!(ended.state, State::Complete);
    assert_eq!(ended.name, "album (1)");
    let written = fixture.storage.file(&placed("album (1)/a.bin"));
    assert_eq!(written.as_deref(), Some(&contents[0][..]));
}

#[tokio::test(start_paused = true)]
async fn overwrite_writes_into_a_folder_and_keeps_what_it_does_not_place() {
    let fixture = under(ConflictPolicy::Overwrite).await;
    fixture.storage.put_folder(placed("album"));
    fixture.storage.put_file(placed("album/a.bin"), THEIRS);
    fixture.storage.put_file(placed("album/notes.txt"), THEIRS);
    let (builder, contents) = two_files(Version::V1);
    let job = add(&fixture, &builder, &contents).await;

    let ended = run(&fixture, &job).await;

    assert_eq!(ended.state, State::Complete);
    assert_eq!(ended.name, "album");
    let storage = &fixture.storage;
    assert_eq!(
        storage.file(&placed("album/a.bin")).as_deref(),
        Some(&contents[0][..])
    );
    assert_eq!(storage.trashed(&placed("album/a.bin")).as_deref(), Some(THEIRS));
    assert_eq!(
        storage.file(&placed("album/notes.txt")).as_deref(),
        Some(THEIRS),
        "an entry it does not place was touched"
    );
}

#[tokio::test(start_paused = true)]
async fn no_part_opens_through_a_link_below_the_folder() {
    let data: Vec<u8> = (0..20_000).map(|index| (index % 233) as u8).collect();
    let nested = TorrentBuilder::new("album", Version::V1).file(&["disc", "a.bin"], data.clone());
    let (flat, contents) = two_files(Version::V1);
    let cases = [
        (nested, vec![data], "album/disc", elsewhere()),
        (flat, contents, "album/a.bin.bwpart", elsewhere().join("a.bin")),
    ];
    for (builder, contents, link, points_to) in cases {
        let fixture = under(ConflictPolicy::Overwrite).await;
        fixture.storage.put_folder(placed("album"));
        let job = add(&fixture, &builder, &contents).await;
        fixture.storage.put_link(placed(link), &points_to);

        let ended = run(&fixture, &job).await;

        assert!(
            matches!(ended.state, State::Failed(_)),
            "it ran through {link}: {ended:?}"
        );
        assert_eq!(fixture.swarm.told(job.id).joins, 0, "it fetched through {link}");
        for outside in [elsewhere().join("a.bin"), points_to] {
            let outside = TargetPath::new(outside).expect("absolute");
            let part = fixture.storage.part_size(&outside).await.expect("part_size");
            assert_eq!(part, None, "a part was made through {link}");
        }
    }
}
