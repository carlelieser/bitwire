//! What Bitwire calls itself (FEATURES F-2.10 "Peer identity"): the peer
//! id prefix bw-core gives a version, and, with libtorrent, what a peer
//! that connects reads in the handshake.

use bw_adapter_torrent::identity::{client_name, client_prefix, user_agent};
use bw_core::client::{ComponentTooLarge, client_version, prefix_for};

fn prefix(major: u64, minor: u64, patch: u64, pre: &str) -> Result<String, ComponentTooLarge> {
    prefix_for(major, minor, patch, pre).map(|prefix| String::from_utf8(prefix.to_vec()).expect("ASCII"))
}

#[test]
fn a_release_names_its_version_and_a_zero() {
    assert_eq!(prefix(0, 3, 0, ""), Ok("-BV0300-".to_owned()));
    assert_eq!(prefix(1, 12, 0, ""), Ok("-BV1C00-".to_owned()));
    assert_eq!(prefix(35, 0, 9, ""), Ok("-BVZ090-".to_owned()));
}

#[test]
fn a_pre_release_ends_in_z() {
    assert_eq!(prefix(0, 1, 0, "dev"), Ok("-BV010Z-".to_owned()));
    assert_eq!(prefix(0, 3, 0, "rc.1"), Ok("-BV030Z-".to_owned()));
}

#[test]
fn a_part_no_character_holds_is_refused() {
    assert_eq!(prefix(36, 0, 0, ""), Err(ComponentTooLarge { component: 36 }));
    assert_eq!(prefix(0, 100, 0, ""), Err(ComponentTooLarge { component: 100 }));
}

#[test]
fn this_build_names_its_own_version() {
    let version = client_version();
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
    assert_eq!(client_name(), format!("Bitwire {version}"));
    assert_eq!(user_agent(), format!("Bitwire/{version}"));
    assert_eq!(client_prefix().len(), 8);
}

#[cfg(feature = "libtorrent")]
mod wire {
    use std::net::SocketAddr;

    use bw_adapter_torrent::identity::{client_name, client_prefix};
    use bw_adapter_torrent::session::{Session, Settings};
    use bw_core::torrent::Metainfo;
    use bw_core::torrent::bencode::{self, Dict, Value};
    use bw_core::torrent::limits::DECODE;
    use bw_testkit::torrent::{TorrentBuilder, Version};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    use crate::support::session::{Side, clock, torrent, within_ticks};

    const PROTOCOL: &[u8] = b"\x13BitTorrent protocol";
    /// The reserved bit of BEP 10's extension protocol.
    const EXTENSIONS: [u8; 8] = [0, 0, 0, 0, 0, 0x10, 0, 0];

    /// What a session sends a peer that connects to it: its peer id, and
    /// its extension handshake.
    struct Greeting {
        peer_id: Vec<u8>,
        extensions: Vec<u8>,
    }

    async fn greeting(stream: &mut TcpStream, info_hash: [u8; 20]) -> Greeting {
        let mut handshake = PROTOCOL.to_vec();
        handshake.extend_from_slice(&EXTENSIONS);
        handshake.extend_from_slice(&info_hash);
        handshake.extend_from_slice(b"-XX0000-000000000000");
        stream.write_all(&handshake).await.expect("sends");
        let mut answer = [0; 68];
        stream.read_exact(&mut answer).await.expect("answered");
        assert_eq!(&answer[..20], PROTOCOL, "a BitTorrent handshake");
        assert_eq!(&answer[28..48], &info_hash, "for the torrent asked");
        loop {
            let mut length = [0; 4];
            stream.read_exact(&mut length).await.expect("a message");
            let mut message = vec![0; u32::from_be_bytes(length) as usize];
            stream.read_exact(&mut message).await.expect("a message");
            if message.starts_with(&[20, 0]) {
                let peer_id = answer[48..].to_vec();
                let extensions = message[2..].to_vec();
                return Greeting { peer_id, extensions };
            }
        }
    }

    /// Connects to a session that seeds `metainfo`, and reads its greeting.
    async fn greet(metainfo: Metainfo) -> Greeting {
        let info_hash = metainfo.info_hashes().v1().expect("a v1 hash");
        let seeding = Side::new(metainfo, "/seed", true).await;
        let session = Session::start(&Settings::loopback(), clock())
            .await
            .expect("starts");
        seeding.add(&session, &[]).await;
        let port = session.listen_port().await.expect("listens");
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect(address).await.expect("connects");
        let greeting = within_ticks("greeting", greeting(&mut stream, info_hash)).await;
        drop(stream);
        within_ticks("session end", session.shutdown()).await;
        greeting
    }

    fn handshake(bytes: &[u8]) -> Dict<'_> {
        match bencode::decode(bytes, DECODE).expect("bencoded") {
            Value::Dict(dict) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_peer_reads_the_prefix_and_the_client_name() {
        let greeting = greet(torrent(Version::V1)).await;

        assert_eq!(&greeting.peer_id[..8], client_prefix().as_bytes());
        let random = &greeting.peer_id[8..];
        assert!(random.iter().all(u8::is_ascii_graphic), "{random:?}");
        let extensions = handshake(&greeting.extensions);
        assert_eq!(extensions.bytes("v"), Some(client_name().as_bytes()));
    }

    #[tokio::test]
    async fn a_private_torrent_offers_no_peer_exchange() {
        let [first, second] = crate::support::session::contents();
        let bytes = TorrentBuilder::new("t", Version::V1)
            .piece_length(crate::support::session::PIECE)
            .file(&["a"], first)
            .file(&["b"], second)
            .private()
            .build();
        let private = Metainfo::parse(&bytes).expect("parses");

        let public = greet(torrent(Version::V1)).await;
        let private = greet(private).await;

        let offers = |greeting: &Greeting, name: &str| {
            let extensions = handshake(&greeting.extensions);
            extensions
                .dict("m")
                .expect("a list of extensions")
                .get(name)
                .is_some()
        };
        assert!(offers(&public, "ut_pex"), "a public torrent offers it");
        assert!(!offers(&private, "ut_pex"), "a private torrent does not");
    }
}
