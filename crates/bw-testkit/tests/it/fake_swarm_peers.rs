//! The fake swarm's peers: a private torrent's come only from the core,
//! one call takes a bounded number, and metadata a peer lies about is
//! refused by the core.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use bw_core::ports::{ClockPort, MAX_ADDED_PEERS, StoragePort, SwarmEvent, SwarmPort as _, SwarmSession};
use bw_core::time::Timestamp;
use bw_core::torrent::{FilePriority, Metainfo, MetainfoErrorKind};
use bw_testkit::fakes::{FakeSwarm, ManualClock, Script};
use bw_testkit::torrent::Version;
use futures_util::FutureExt as _;

use crate::support::swarm::{JOB, builder, contents, event, job, join, join_with, pieces, storage};

#[test]
fn a_private_torrent_finds_no_peers_of_its_own() {
    let swarm = FakeSwarm::default();
    let torrent = swarm.seed(
        &builder(Version::V1).private().build(),
        &contents(),
        Script::default(),
    );
    let joined = join_with(swarm, torrent, vec![FilePriority::Normal; 2]);
    let mut joined = joined.now_or_never().expect("joins at once");
    assert!(
        matches!(event(joined.session.as_mut()), SwarmEvent::Stats(_)),
        "fetched with no peers given"
    );
    assert!(!joined.swarm.told(JOB).has_discovered, "looked for peers itself");
    joined.session.add_peers(&[FakeSwarm::PEER]);
    assert_eq!(pieces(joined.session.as_mut()).1, SwarmEvent::Finished);
    assert!(!joined.swarm.told(JOB).has_discovered);
}

#[test]
fn a_public_torrent_finds_peers_without_being_given_any() {
    let mut joined = join(Script::default(), vec![FilePriority::Normal; 2]);
    assert_eq!(pieces(joined.session.as_mut()).1, SwarmEvent::Finished);
    assert!(joined.swarm.told(JOB).has_discovered);
}

#[test]
fn one_add_peers_call_takes_at_most_the_bound() {
    let joined = join(Script::default(), vec![FilePriority::Normal; 2]);
    let peers: Vec<SocketAddr> = (0..300_u16)
        .map(|port| SocketAddr::new(Ipv4Addr::LOCALHOST.into(), 10_000 + port))
        .collect();
    joined.session.add_peers(&peers);
    assert_eq!(joined.swarm.told(JOB).peers, peers[..MAX_ADDED_PEERS]);
}

#[test]
fn metadata_a_lying_peer_sends_is_refused_by_the_core() {
    let swarm = FakeSwarm::default();
    let script = Script {
        sends_wrong_metadata: true,
        ..Script::default()
    };
    let torrent = swarm.seed(&builder(Version::Hybrid).build(), &contents(), script);
    let mut job = job(&torrent, &[], Vec::new());
    job.torrent = None;
    let storage = storage() as Arc<dyn StoragePort>;
    let mut session = swarm
        .join(job, storage)
        .now_or_never()
        .expect("at once")
        .expect("join");
    let SwarmEvent::Metadata(info) = event(session.as_mut()) else {
        panic!("no metadata");
    };
    let refused = Metainfo::from_fetched_info(&info, &torrent.info_hashes()).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::InfoHashMismatch);
}

/// A session joined by magnet link for `torrent`, which `is_allowed` to
/// find peers of its own, given none.
fn magnet_session(swarm: &FakeSwarm, torrent: &Arc<Metainfo>, is_allowed: bool) -> Box<dyn SwarmSession> {
    let mut job = job(torrent, &[], Vec::new());
    job.torrent = None;
    job.is_discovery_allowed = is_allowed;
    let joined = swarm.join(job, storage() as Arc<dyn StoragePort>);
    joined.now_or_never().expect("at once").expect("join")
}

#[test]
fn a_private_magnet_stops_finding_peers_once_its_metadata_shows_it() {
    let swarm = FakeSwarm::default();
    let private = builder(Version::V1).private().build();
    let torrent = swarm.seed(&private, &contents(), Script::default());
    let mut session = magnet_session(&swarm, &torrent, true);
    assert!(matches!(event(session.as_mut()), SwarmEvent::Metadata(_)));
    assert!(
        swarm.told(JOB).has_discovered,
        "privacy is not known before the metadata"
    );
    assert!(matches!(event(session.as_mut()), SwarmEvent::Stats(_)));
    assert!(
        !swarm.told(JOB).is_discovering,
        "still discovering a private torrent"
    );
}

#[test]
fn a_magnet_finds_peers_of_its_own_only_once_allowed() {
    let swarm = FakeSwarm::default();
    let torrent = swarm.seed(&builder(Version::V1).build(), &contents(), Script::default());
    let mut session = magnet_session(&swarm, &torrent, false);
    assert!(
        matches!(event(session.as_mut()), SwarmEvent::Stats(_)),
        "fetched unallowed"
    );
    assert!(!swarm.told(JOB).has_discovered, "discovered before allowed");
    session.allow_discovery();
    assert!(matches!(event(session.as_mut()), SwarmEvent::Metadata(_)));
    assert!(swarm.told(JOB).is_discovering);
}

#[test]
fn a_quiet_session_sends_stats_each_second_of_its_clock() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let swarm = FakeSwarm::with_clock(Arc::clone(&clock) as Arc<dyn ClockPort>);
    let torrent = swarm.seed(&builder(Version::V1).build(), &contents(), Script::default());
    let mut session = magnet_session(&swarm, &torrent, false);
    let mut quiet = session.next_event();
    assert!(
        (&mut quiet).now_or_never().is_none(),
        "stats before a second passed"
    );
    clock.advance(FakeSwarm::STATS_EVERY);
    let stats = quiet.now_or_never().expect("stats once a second passed");
    assert!(matches!(stats, SwarmEvent::Stats(_)), "{stats:?}");
}
