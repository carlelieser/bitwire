//! How a torrent's trackers are chosen and bounded (FEATURES F-2.10):
//! BEP 12 tiers, each tracker's backoff, the caps on announces in flight,
//! the deadline on leaving, and what a client is shown of them.

use std::sync::Arc;
use std::time::Duration;

use bw_app::{Data, QueueChange, TorrentSource, TrackerOutcome, TrackerView};
use bw_core::job::State;
use bw_core::torrent::announce::{AnnounceEvent, TrackerError, TrackerErrorKind};
use bw_testkit::fakes::Script;
use bw_testkit::torrent::{TorrentBuilder, Version};

use crate::support::announcing::{tiered, unreachable, url};
use crate::support::swarm::{SwarmFixture, two_files};
use crate::support::within;

const FIRST: &str = "udp://first.example:6969/announce";
const SECOND: &str = "https://second.example/a?passkey=secret";
const THIRD: &str = "http://third.example/announce";

/// A private torrent, which no peer joins: its job stays in its swarm.
fn lonely(fixture: &SwarmFixture, name: &str, tiers: &[&[&str]]) -> Arc<Vec<u8>> {
    let content: Vec<u8> = name.bytes().cycle().take(20_000).collect();
    let builder = TorrentBuilder::new(name, Version::V1)
        .private()
        .single(content.clone());
    let bytes = tiered(&builder, tiers);
    fixture.swarm.seed(&bytes, &[content], Script::default());
    Arc::new(bytes)
}

#[tokio::test(start_paused = true)]
async fn a_tier_is_tried_in_order_and_the_tracker_that_answers_goes_first() {
    let fixture = SwarmFixture::start().await;
    let bytes = lonely(&fixture, "tiers", &[&[FIRST, SECOND], &[THIRD]]);
    fixture.tracker.answer(&url(FIRST), unreachable());

    fixture.add(TorrentSource::File(bytes)).await;
    let announced = fixture.announces(3).await;

    let asked: Vec<_> = announced.iter().map(|sent| sent.tracker.as_str()).collect();
    assert_eq!(asked, [FIRST, SECOND, SECOND]);
    let at: Vec<_> = announced.iter().map(|sent| sent.at.expect("timed")).collect();
    assert_eq!(at[2] - at[1], Duration::from_secs(1800));
    assert_eq!(announced[1].announce.event, AnnounceEvent::Started);
    assert_eq!(announced[2].announce.event, AnnounceEvent::Regular);
}

#[tokio::test(start_paused = true)]
async fn a_failing_tracker_waits_longer_after_each_failure_and_never_fails_the_job() {
    let fixture = SwarmFixture::start().await;
    let bytes = lonely(&fixture, "backoff", &[&[FIRST]]);
    for _ in 0..4 {
        fixture.tracker.answer(&url(FIRST), unreachable());
    }

    let job = fixture.add(TorrentSource::File(bytes)).await;
    let announced = fixture.announces(5).await;

    let at: Vec<_> = announced.iter().map(|sent| sent.at.expect("timed")).collect();
    let waits: Vec<_> = at.windows(2).map(|pair| (pair[1] - pair[0]).as_secs()).collect();
    assert_eq!(waits, [30, 60, 120, 240]);
    assert!(
        announced
            .iter()
            .all(|sent| sent.announce.event == AnnounceEvent::Started)
    );
    assert_eq!(fixture.engine.job(job.id).await.unwrap().state, State::Active);
}

#[tokio::test(start_paused = true)]
async fn one_announce_of_a_torrent_and_eight_of_the_engine_are_in_flight_at_once() {
    let fixture = SwarmFixture::start().await;
    let queue = fixture.engine.default_queue();
    let wider = QueueChange {
        max_active: Some(20),
        ..QueueChange::default()
    };
    fixture.engine.update_queue(queue, wider).await.unwrap();
    let mut jobs = Vec::new();
    for index in 0..10 {
        let tracker = format!("http://t{index}.example/announce");
        fixture.tracker.hold(&url(&tracker));
        let bytes = lonely(&fixture, &format!("job{index}"), &[&[&tracker], &[THIRD]]);
        jobs.push(fixture.add(TorrentSource::File(bytes)).await);
    }
    let tracker = Arc::clone(&fixture.tracker);
    fixture
        .watch()
        .until("eight announces held", async || match tracker.in_flight() {
            (8, _) => Ok(()),
            other => Err(format!("{other:?}")),
        })
        .await;
    crate::support::idle().await;

    assert_eq!(fixture.tracker.in_flight(), (8, 8));
    assert!(
        fixture
            .tracker
            .announced()
            .iter()
            .all(|sent| sent.tracker.as_str() != THIRD)
    );
    fixture.tracker.release();
    let announced = fixture.announces(10).await;
    assert_eq!(fixture.tracker.in_flight().1, 8);
    assert!(announced.iter().all(|sent| sent.tracker.as_str() != THIRD));
    assert_eq!(jobs.len(), 10);
}

#[tokio::test(start_paused = true)]
async fn a_tracker_that_never_answers_stopped_holds_a_removal_and_the_engine_stop_for_five_seconds() {
    let fixture = SwarmFixture::start().await;
    let removed = lonely(&fixture, "removed", &[&[FIRST]]);
    let stopped = lonely(&fixture, "stopped", &[&[SECOND]]);
    let removed = fixture.add(TorrentSource::File(removed)).await;
    fixture.add(TorrentSource::File(stopped)).await;
    fixture.announces(2).await;
    fixture.tracker.hold(&url(FIRST));
    fixture.tracker.hold(&url(SECOND));

    let start = tokio::time::Instant::now();
    let removal = within(fixture.engine.remove(removed.id, Data::KeepFinished)).await;
    removal.expect("the removal ends").unwrap();
    assert_eq!(start.elapsed(), Duration::from_secs(5));
    let start = tokio::time::Instant::now();
    within(fixture.engine.stop()).await.expect("the engine stops");
    assert_eq!(start.elapsed(), Duration::from_secs(5));

    let farewells: Vec<_> = fixture.tracker.announced()[2..]
        .iter()
        .map(|sent| (sent.tracker.as_str().to_owned(), sent.announce.event))
        .collect();
    let expected = [(FIRST, AnnounceEvent::Stopped), (SECOND, AnnounceEvent::Stopped)];
    assert_eq!(
        farewells,
        expected.map(|(tracker, event)| (tracker.to_owned(), event))
    );
    assert!(!fixture.swarm.is_any_live());
}

#[tokio::test(start_paused = true)]
async fn a_client_sees_trackers_by_origin_and_what_they_said_cleaned() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let bytes = lonely(&fixture, "shown", &[&[SECOND], &[FIRST]]);
    let refusal = TrackerError::new(TrackerErrorKind::Refused, "bad \u{202e}passkey\u{7}");
    fixture.tracker.answer(&url(SECOND), Err(refusal));
    let job = fixture.add(TorrentSource::File(bytes)).await;

    let listed = fixture.engine.torrent_trackers(job.id).await.unwrap();
    let origins = [("https://second.example", 0), ("udp://first.example:6969", 1)];
    let expected = origins.map(|(origin, tier)| TrackerView {
        origin: origin.to_owned(),
        tier,
        last: None,
    });
    assert_eq!(listed, expected);
    assert_eq!(fixture.tracker.announced(), [], "a queued job announces nothing");

    fixture
        .engine
        .resume_queue(fixture.engine.default_queue())
        .await
        .unwrap();
    fixture.announces(2).await;
    let shown = fixture.engine.torrent_trackers(job.id).await.unwrap();
    let failed = TrackerOutcome::Failed {
        kind: TrackerErrorKind::Refused,
        message: "bad passkey".to_owned(),
    };
    assert_eq!(shown[0].last, Some(failed));
    let answered = TrackerOutcome::Answered {
        peers: 0,
        seeders: None,
        leechers: None,
        warning: None,
    };
    assert_eq!(shown[1].last, Some(answered));
}

#[tokio::test(start_paused = true)]
async fn a_torrent_without_trackers_announces_nothing() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;
    assert_eq!(fixture.tracker.announced(), []);
}
