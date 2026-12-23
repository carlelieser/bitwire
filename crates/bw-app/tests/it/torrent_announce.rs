//! What a running torrent tells its trackers and when (FEATURES F-2.10,
//! "Announces"): `started` with the swarm's listening port as it joins,
//! the tracker's interval within bounds, `completed` and `stopped` as it
//! leaves, every hash of a hybrid, and peers handed to the session.

use std::sync::Arc;
use std::time::Duration;

use bw_app::TorrentSource;
use bw_core::job::State;
use bw_core::torrent::announce::{AnnounceEvent, AnnounceReply};
use bw_testkit::fakes::{FakeSwarm, Script};
use bw_testkit::torrent::Version;

use crate::support::announcing::{answer, url};
use crate::support::settings;
use crate::support::swarm::{SwarmFixture, two_files};

const TRACKER: &str = "https://tracker.example/announce?passkey=secret";

#[tokio::test(start_paused = true)]
async fn a_private_torrent_announces_started_then_completed_and_stopped_and_gets_peers_only_so() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    let builder = builder.private().tracker(TRACKER);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    fixture.tracker.answer(
        &url(TRACKER),
        answer(Duration::from_secs(1800), &[FakeSwarm::PEER]),
    );

    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    let announced = fixture.tracker.announced();
    let events: Vec<_> = announced.iter().map(|sent| sent.announce.event).collect();
    use AnnounceEvent::{Completed, Started, Stopped};
    assert_eq!(events, [Started, Completed, Stopped]);
    let (started, stopped) = (&announced[0].announce, &announced[2].announce);
    assert_eq!(announced[0].tracker, url(TRACKER));
    assert_eq!(started.info_hash, builder.info_hashes().0);
    assert_eq!(
        (started.port, started.left, started.wanted),
        (FakeSwarm::LISTEN_PORT, 70_000, 50)
    );
    assert_eq!((stopped.left, stopped.wanted, stopped.uploaded), (0, 0, 0));
    assert!(stopped.downloaded >= started.downloaded);
    assert!(announced.iter().all(|sent| sent.announce.key == started.key));
    let told = fixture.swarm.told(job.id);
    assert_eq!(told.peers, [FakeSwarm::PEER]);
    assert!(
        !told.has_discovered,
        "a private torrent finds peers only through its trackers"
    );
}

#[tokio::test(start_paused = true)]
async fn nothing_is_announced_while_the_swarm_listens_on_no_port() {
    let fixture = SwarmFixture::start().await;
    fixture.swarm.set_listening(false);
    let (builder, contents) = two_files(Version::V2);
    let bytes = fixture.seed(&builder.private().tracker(TRACKER), &contents, Script::default());
    fixture.tracker.answer(
        &url(TRACKER),
        answer(Duration::from_secs(1800), &[FakeSwarm::PEER]),
    );
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Active).await;

    tokio::time::sleep(Duration::from_secs(10 * 60)).await;
    assert_eq!(fixture.tracker.announced(), []);
    fixture.swarm.set_listening(true);

    let announced = fixture.announces(1).await;
    assert_eq!(announced[0].announce.port, FakeSwarm::LISTEN_PORT);
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn announces_again_on_the_interval_never_sooner_than_the_minimum_and_within_bounds() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    // No peers ever come, so the private torrent stays in its swarm.
    let bytes = fixture.seed(&builder.private().tracker(TRACKER), &contents, Script::default());
    let tracker = url(TRACKER);
    let replies = [
        (Duration::from_secs(400), Some(Duration::from_secs(1000))),
        (Duration::ZERO, None),
        (Duration::from_secs(30 * 24 * 60 * 60), None),
    ];
    for (interval, min_interval) in replies {
        let reply = AnnounceReply {
            interval,
            min_interval,
            ..AnnounceReply::default()
        };
        fixture.tracker.answer(&tracker, Ok(reply));
    }
    let job = fixture.add(TorrentSource::File(bytes)).await;

    let announced = fixture.announces(3).await;
    let at: Vec<_> = announced.iter().map(|sent| sent.at.expect("timed")).collect();
    assert_eq!(at[1] - at[0], Duration::from_secs(1000));
    assert_eq!(
        at[2] - at[1],
        Duration::from_secs(5 * 60),
        "an interval of 0 is raised"
    );
    tokio::time::sleep(Duration::from_secs(60 * 60 - 1)).await;
    assert_eq!(fixture.tracker.announced().len(), 3);
    let announced = fixture.announces(4).await;
    let last = announced[3].at.expect("timed");
    assert_eq!(
        last - at[2],
        Duration::from_secs(60 * 60),
        "30 days is cut to an hour"
    );
    assert_eq!(announced[3].announce.event, AnnounceEvent::Regular);
    let job = fixture.engine.job(job.id).await.unwrap();
    assert_eq!(job.state, State::Active);
}

#[tokio::test(start_paused = true)]
async fn a_hybrid_announces_both_of_its_hashes() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::Hybrid);
    let builder = builder.private().tracker(TRACKER);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(TorrentSource::File(bytes)).await;

    let announced = fixture.announces(2).await;

    let (v1, v2) = builder.info_hashes();
    let hashes: Vec<_> = announced.iter().map(|sent| sent.announce.info_hash).collect();
    assert_eq!(hashes, [v1, v2[..20].try_into().unwrap()]);
    assert!(
        announced
            .iter()
            .all(|sent| sent.announce.event == AnnounceEvent::Started)
    );
    assert_eq!(fixture.engine.job(job.id).await.unwrap().state, State::Active);
}

#[tokio::test(start_paused = true)]
async fn the_peer_id_is_random_for_each_run_and_the_key_for_each_torrent() {
    let fixture = SwarmFixture::start().await;
    let (first, contents) = two_files(Version::V1);
    let first = first.private().tracker(TRACKER);
    let second = bw_testkit::torrent::TorrentBuilder::new("other", Version::V1)
        .private()
        .tracker(TRACKER)
        .single(contents[1].clone());
    let first_bytes = fixture.seed(&first, &contents, Script::default());
    let second_bytes = fixture.seed(&second, &contents[1..], Script::default());
    fixture.add(TorrentSource::File(Arc::clone(&first_bytes))).await;
    fixture.add(TorrentSource::File(second_bytes)).await;
    let before = fixture.announces(2).await;

    // The stop tells both trackers; the next run announces again.
    let fixture = fixture.restart(settings()).await;
    let after = fixture.announces(5).await;

    let ids: Vec<_> = after.iter().map(|sent| sent.announce.peer_id).collect();
    assert_eq!(after[3].announce.event, AnnounceEvent::Stopped);
    assert_eq!(ids[..4], [ids[0]; 4], "one peer id for the run");
    assert_ne!(ids[0], ids[4], "another run, another peer id");
    assert!(ids.iter().all(|id| id.starts_with(b"-BW")));
    assert_ne!(
        before[0].announce.key, before[1].announce.key,
        "a key for each torrent"
    );
}
