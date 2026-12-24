//! Discovery (A-42): a torrent not allowed DHT, PEX and LSD joins with
//! libtorrent's flags for them off, and dials no peer that a peer exchange
//! names, until the core allows them; a private torrent never has them.
//! The absence of a dial is watched only once the torrent has dialled a
//! peer it was given.

use std::net::SocketAddr;

use bw_adapter_torrent::session::{Alert, Discovery, Session, Settings, TorrentId};
use bw_core::torrent::Metainfo;
use bw_core::torrent::bencode::{self, Value};
use bw_core::torrent::limits::DECODE;
use bw_testkit::torrent::{TorrentBuilder, Version};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::support::session::{PIECE, Side, clock, contents, tick, torrent, within_ticks};

/// Ticks a peer named by exchange is watched for a dial.
const WATCHED_TICKS: u32 = 30;
/// BEP 10's extended message, and its handshake.
const EXTENDED: u8 = 20;
const OFF: Discovery = Discovery {
    is_dht: false,
    is_pex: false,
    is_lsd: false,
};
const ON: Discovery = Discovery {
    is_dht: true,
    is_pex: true,
    is_lsd: true,
};

/// A raw peer of a session's torrent that speaks BEP 11 peer exchange.
struct Exchanger {
    stream: TcpStream,
    /// The id the session gave `ut_pex`.
    pex: u8,
}

impl Exchanger {
    async fn join(port: u16, info_hash: [u8; 20]) -> Self {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect(address).await.expect("connects");
        let mut handshake = b"\x13BitTorrent protocol".to_vec();
        handshake.extend_from_slice(&[0, 0, 0, 0, 0, 0x10, 0, 0]);
        handshake.extend_from_slice(&info_hash);
        handshake.extend_from_slice(b"-XX0000-000000000000");
        stream.write_all(&handshake).await.expect("sends");
        let mut answer = [0; 68];
        stream.read_exact(&mut answer).await.expect("answered");
        let mut exchanger = Self { stream, pex: 0 };
        exchanger.send(0, b"d1:md6:ut_pexi1eee").await;
        exchanger.pex = exchanger.pex_id().await;
        exchanger
    }

    /// The `ut_pex` id in the session's extension handshake.
    async fn pex_id(&mut self) -> u8 {
        loop {
            let mut length = [0; 4];
            self.stream.read_exact(&mut length).await.expect("a message");
            let mut message = vec![0; u32::from_be_bytes(length) as usize];
            self.stream.read_exact(&mut message).await.expect("a message");
            if !message.starts_with(&[EXTENDED, 0]) {
                continue;
            }
            let Ok(Value::Dict(handshake)) = bencode::decode(&message[2..], DECODE) else {
                panic!("an extension handshake");
            };
            let ids = handshake.dict("m").expect("extensions");
            let Some(id) = ids.integer("ut_pex") else {
                panic!("ut_pex is offered");
            };
            return u8::try_from(id).expect("an extension id");
        }
    }

    async fn send(&mut self, id: u8, payload: &[u8]) {
        let length = u32::try_from(payload.len() + 2).expect("small");
        let mut message = length.to_be_bytes().to_vec();
        message.extend_from_slice(&[EXTENDED, id]);
        message.extend_from_slice(payload);
        self.stream.write_all(&message).await.expect("sends");
    }

    /// Names `peer` in a peer exchange.
    async fn name(&mut self, peer: SocketAddr) {
        let SocketAddr::V4(peer) = peer else {
            panic!("an IPv4 peer")
        };
        let mut payload = b"d5:added6:".to_vec();
        payload.extend_from_slice(&peer.ip().octets());
        payload.extend_from_slice(&peer.port().to_be_bytes());
        payload.extend_from_slice(b"7:added.f1:\x00e");
        self.send(self.pex, &payload).await;
    }
}

/// Watches `session` for [`WATCHED_TICKS`]; fails if `named` is dialled.
async fn not_dialled(session: &Session, named: &TcpListener) {
    let mut ticks = 0;
    while ticks < WATCHED_TICKS {
        tokio::select! {
            _ = named.accept() => panic!("a peer from the exchange was dialled"),
            alerts = session.alerts() => {
                for _ in alerts.iter().filter(|alert| **alert == Alert::Tick) {
                    tick(&mut ticks, "watch");
                }
            }
        }
    }
}

#[tokio::test]
async fn a_torrent_takes_peers_from_an_exchange_only_once_allowed() {
    let mut leeching = Side::new(torrent(Version::V1), "/leech", false).await;
    leeching.is_discovery_allowed = false;
    let session = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let given = TcpListener::bind("127.0.0.1:0").await.expect("binds");
    let id: TorrentId = leeching
        .add(&session, &[given.local_addr().expect("bound")])
        .await;
    // The torrent dials the peer it was given: it is connecting peers.
    within_ticks("dial of the given peer", given.accept())
        .await
        .expect("dialled");
    let port = session.listen_port().await.expect("listens");
    let info_hash = leeching.torrent.info_hashes().v1().expect("a v1 hash");
    let named = TcpListener::bind("127.0.0.1:0").await.expect("binds");
    let peer = named.local_addr().expect("bound");
    let mut exchanger = within_ticks("exchange", Exchanger::join(port, info_hash)).await;

    exchanger.name(peer).await;
    not_dialled(&session, &named).await;
    session.allow_discovery(id).expect("allowed");
    exchanger.name(peer).await;

    within_ticks("dial", named.accept()).await.expect("dialled");
    drop(exchanger);
    session.shutdown().await;
}

/// `metainfo`'s torrent, added to a new session not allowed discovery.
async fn joined(metainfo: Metainfo) -> (Session, TorrentId) {
    let mut leeching = Side::new(metainfo, "/leech", false).await;
    leeching.is_discovery_allowed = false;
    let session = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let id = leeching.add(&session, &[]).await;
    (session, id)
}

#[tokio::test]
async fn a_torrent_joins_with_discovery_off_until_allowed() {
    let (session, id) = joined(torrent(Version::V1)).await;

    let at_join = session.discovery(id).await;
    session.allow_discovery(id).expect("allowed");
    let allowed = session.discovery(id).await;

    assert_eq!(at_join, Ok(OFF));
    assert_eq!(allowed, Ok(ON));
    session.shutdown().await;
}

#[tokio::test]
async fn a_private_torrent_keeps_discovery_off_when_allowed() {
    let [first, second] = contents();
    let bytes = TorrentBuilder::new("t", Version::V1)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
        .private()
        .build();
    let private = Metainfo::parse(&bytes).expect("parses");
    let (session, id) = joined(private).await;

    session.allow_discovery(id).expect("allowed");

    assert_eq!(session.discovery(id).await, Ok(OFF));
    session.shutdown().await;
}
