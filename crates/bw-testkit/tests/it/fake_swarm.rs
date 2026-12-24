//! The fake swarm meets the `SwarmPort` contract, and follows its script
//! one step per event. Every event is taken with `now_or_never`: the fake
//! never waits on anything but its script, so a step that does not come
//! at once fails the test instead of hanging it.

use bw_core::ports::{StorageErrorKind, SwarmEvent};
use bw_core::torrent::FilePriority;
use bw_testkit::contract;
use bw_testkit::fakes::{FakeSwarm, Script, SlotNaming};
use bw_testkit::torrent::{TorrentBuilder, Version};
use futures_util::FutureExt as _;

use crate::support::swarm::{JOB, builder, contents, event, folder, join, pieces, read, storage};

fn run_contract(builder: TorrentBuilder) {
    run_contract_with(builder, Script::default());
}

fn run_contract_with(builder: TorrentBuilder, script: Script) {
    let swarm = FakeSwarm::default();
    let torrent = swarm.seed(&builder.build(), &contents(), script);
    let fixture = contract::swarm::Fixture {
        torrent,
        contents: contents(),
        storage: storage(),
        folder: folder(),
        peers: vec![FakeSwarm::PEER],
    };
    let run = contract::swarm::run(&swarm, &swarm, &fixture);
    run.now_or_never().expect("the contract ran without waiting");
}
#[test]
fn the_fake_swarm_meets_the_contract_for_every_version() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        run_contract(builder(version));
    }
}

#[test]
fn the_fake_swarm_meets_the_contract_for_a_private_torrent() {
    run_contract(builder(Version::V1).private());
}

#[test]
#[should_panic(expected = "piece 2's slot was written before it was named")]
fn the_contract_refuses_a_swarm_that_writes_a_slot_before_naming_it() {
    let script = Script {
        naming: SlotNaming::MidSlot,
        ..Script::default()
    };
    run_contract_with(builder(Version::V1), script);
}

#[test]
#[should_panic(expected = "piece 2's slot was named twice")]
fn the_contract_refuses_a_swarm_that_names_a_slot_twice() {
    let script = Script {
        naming: SlotNaming::Twice,
        ..Script::default()
    };
    run_contract_with(builder(Version::V1), script);
}

#[test]
#[should_panic(expected = "was reported durable before it was verified")]
fn the_contract_refuses_a_swarm_that_reports_a_piece_durable_before_verifying_it() {
    let script = Script {
        reports_durable_first: true,
        ..Script::default()
    };
    run_contract_with(builder(Version::V1), script);
}

#[test]
#[should_panic(expected = "count was raised before slot")]
fn the_contract_refuses_a_swarm_that_writes_a_count_before_its_entry() {
    let script = Script {
        naming: SlotNaming::CountAhead,
        ..Script::default()
    };
    run_contract_with(builder(Version::V1), script);
}

#[test]
#[should_panic(expected = "failed after it was verified")]
fn the_contract_refuses_a_swarm_that_fails_a_piece_after_verifying_it() {
    let script = Script {
        fails_after_verified: true,
        ..Script::default()
    };
    run_contract_with(builder(Version::V1), script);
}

#[test]
#[should_panic(expected = "was reported durable before its bytes were written")]
fn the_contract_refuses_a_swarm_that_reports_unwritten_bytes_durable() {
    let script = Script {
        skips_store_writes: true,
        ..Script::default()
    };
    run_contract_with(builder(Version::V1), script);
}

#[test]
fn a_corrupt_piece_fails_once_then_verifies() {
    let script = Script {
        corrupt: vec![1],
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]);
    let (seen, last) = pieces(joined.session.as_mut());
    use SwarmEvent::{PieceFailed, PieceVerified};
    let expected = [
        PieceVerified(0),
        PieceFailed(1),
        PieceVerified(1),
        PieceVerified(2),
        PieceVerified(3),
    ];
    assert_eq!((seen.as_slice(), last), (&expected[..], SwarmEvent::Finished));
    assert_eq!(
        read(&joined, 0, 40_000),
        contents()[0],
        "the bad bytes were written over"
    );
}

#[test]
fn an_event_dropped_mid_write_keeps_its_piece_and_its_corruption() {
    let script = Script {
        corrupt: vec![0],
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]);
    joined.storage.hold();
    assert!(
        joined.session.next_event().now_or_never().is_none(),
        "the write waits"
    );
    joined.storage.release();
    let (seen, _) = pieces(joined.session.as_mut());
    assert_eq!(
        seen[..2],
        [SwarmEvent::PieceFailed(0), SwarmEvent::PieceVerified(0)]
    );
}

#[test]
fn pieces_of_better_files_come_first() {
    let mut joined = join(Script::default(), vec![FilePriority::Low, FilePriority::High]);
    let (seen, _) = pieces(joined.session.as_mut());
    let order: Vec<_> = seen
        .iter()
        .map(|event| match event {
            SwarmEvent::PieceVerified(piece) => *piece,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(order, [2, 3, 0, 1]);
}

#[test]
fn a_piece_shared_with_a_skipped_file_waits_for_a_part_store() {
    let mut joined = join(Script::default(), vec![FilePriority::Skip, FilePriority::High]);
    let (seen, last) = pieces(joined.session.as_mut());
    // Piece 2 also holds the first file's last bytes, which have nowhere to go.
    assert_eq!(
        (seen.as_slice(), last),
        (&[SwarmEvent::PieceVerified(3)][..], SwarmEvent::Finished)
    );
    joined
        .session
        .set_file_priorities(&[FilePriority::Low, FilePriority::High]);
    assert!(
        matches!(event(joined.session.as_mut()), SwarmEvent::Stats(_)),
        "no part, so nothing more to fetch"
    );
    assert_eq!(joined.swarm.told(JOB).priorities.len(), 2);
}

#[test]
fn a_scripted_failure_ends_the_session() {
    let script = Script {
        fail_after: Some(2),
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]);
    let (seen, last) = pieces(joined.session.as_mut());
    assert_eq!(seen.len(), 2);
    assert!(matches!(last, SwarmEvent::Failed(_)), "{last:?}");
    assert!(
        joined.session.next_event().now_or_never().is_none(),
        "a failed session waits"
    );
}

#[test]
fn a_full_disk_stops_the_session_with_the_storage_error() {
    let mut joined = join(Script::default(), vec![FilePriority::Normal; 2]);
    joined.storage.fail_writes();
    let (_, last) = pieces(joined.session.as_mut());
    let SwarmEvent::StorageFailed(error) = last else {
        panic!("not a storage failure: {last:?}");
    };
    assert_eq!(error.kind, StorageErrorKind::NoSpace);
}

#[test]
fn a_finished_session_uploads_under_its_rate_and_records_what_it_was_told() {
    let script = Script {
        upload_per_event: 5_000,
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]);
    assert_eq!(pieces(joined.session.as_mut()).1, SwarmEvent::Finished);
    let SwarmEvent::Stats(stats) = event(joined.session.as_mut()) else {
        panic!("no upload");
    };
    assert_eq!((stats.uploaded, stats.upload_rate), (5_000, 5_000));
    joined.session.set_rates(None, Some(1_000));
    let SwarmEvent::Stats(stats) = event(joined.session.as_mut()) else {
        panic!("no upload");
    };
    assert_eq!(
        (stats.uploaded, stats.downloaded),
        (6_000, joined.torrent.total_size())
    );
    joined.session.set_rates(None, Some(0));
    let SwarmEvent::Stats(stats) = event(joined.session.as_mut()) else {
        panic!("no stats while held");
    };
    assert_eq!(stats.uploaded, 6_000, "a rate of 0 uploads nothing");
    assert!(joined.swarm.told(JOB).is_live);
    let left = joined.session.leave().now_or_never().expect("leaves at once");
    left.expect("flushes");
    let told = joined.swarm.told(JOB);
    assert_eq!((told.joins, told.is_live), (1, false));
    assert_eq!(told.rates, [(None, None), (None, Some(1_000)), (None, Some(0))]);
    assert!(!joined.swarm.is_any_live());
}

#[test]
#[should_panic(expected = "seeded contents do not hash")]
fn seeding_contents_other_than_the_torrent_s_fails_there() {
    let mut wrong = contents();
    wrong[1][0] ^= 0xff;
    FakeSwarm::default().seed(&builder(Version::V1).build(), &wrong, Script::default());
}

#[test]
#[should_panic(expected = "seeded contents do not hash")]
fn seeding_a_v2_file_s_other_contents_fails_there() {
    let mut wrong = contents();
    wrong[0][0] ^= 0xff;
    FakeSwarm::default().seed(&builder(Version::V2).build(), &wrong, Script::default());
}
