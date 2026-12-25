//! A torrent job's files under each conflict policy (FEATURES F-2.10,
//! F-4.2): what a file already at a place does, before fetching and at
//! the finish.

use bw_app::Settings;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::path::ConflictPolicy;
use bw_core::ports::FailureDetail;
use bw_testkit::fakes::Script;
use bw_testkit::torrent::Version;

use crate::support::swarm::{SwarmFixture, placed, two_files};
use crate::support::{Setup, settings};

const THEIRS: &[u8] = b"someone else's file";

async fn under(conflict: ConflictPolicy) -> SwarmFixture {
    let setup = Setup {
        settings: Settings {
            conflict,
            ..settings()
        },
        ..Setup::default()
    };
    SwarmFixture::start_with(setup, Default::default()).await
}

#[tokio::test(start_paused = true)]
async fn skip_fails_before_fetching_when_a_selected_file_is_there() {
    let fixture = under(ConflictPolicy::Skip).await;
    fixture.hold_queue().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(bw_app::TorrentSource::File(bytes)).await;
    fixture.storage.put_file(placed("album/b.bin"), THEIRS);

    fixture
        .engine
        .resume_queue(fixture.engine.default_queue())
        .await
        .expect("queue runs");
    let failed = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    let kind = Failure {
        kind: JobErrorKind::FileExists,
        failed_step: None,
    };
    assert_eq!(failed.state, State::Failed(kind));
    assert_eq!(failed.failure_detail(), Some(FailureDetail::ConflictSkip));
    assert_eq!(
        fixture.swarm.told(job.id).joins,
        0,
        "it fetched for a file it keeps"
    );
    assert_eq!(
        fixture.storage.file(&placed("album/b.bin")).as_deref(),
        Some(THEIRS)
    );
}
