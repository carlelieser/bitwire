//! One announce to a UDP tracker (BEP 15): connect, then announce, each
//! sent again with a longer wait when nothing comes back.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Instant;

use bw_core::torrent::announce::{Announce, AnnounceReply, TrackerError, TrackerErrorKind, udp};
use tokio::net::UdpSocket;
use url::{Host, Url};

use super::guard::{Reach, not_public};
use super::{TrackerClient, unreachable};

pub(super) async fn announce(
    client: &TrackerClient,
    tracker: &Url,
    announce: &Announce,
) -> Result<AnnounceReply, TrackerError> {
    let address = resolve(tracker, client.reach).await?;
    let socket = bind(address).await?;
    let mut connection: Option<(u64, Instant)> = None;
    let mut tries = 0;
    while tries < udp::MAX_TRIES {
        let wait = udp::timeout(tries);
        let now = client.clock.now();
        let live = connection.filter(|&(_, since)| now.duration_since(since) < udp::CONNECTION_LIFETIME);
        let transaction = transaction_id()?;
        let answer = match live {
            None => {
                exchange(
                    client,
                    &socket,
                    &udp::connect_request(transaction),
                    transaction,
                    wait,
                )
                .await?
            }
            Some((id, _)) => {
                let request = udp::announce_request(id, transaction, announce);
                exchange(client, &socket, &request, transaction, wait).await?
            }
        };
        match (answer, live) {
            (None, _) => tries += 1,
            (Some(datagram), None) => connection = Some((udp::read_connect(&datagram, transaction)?, now)),
            (Some(datagram), Some(_)) => {
                return udp::read_announce(&datagram, transaction, address.is_ipv6());
            }
        }
    }
    Err(unreachable("the tracker sent nothing in time"))
}

/// The first address of the tracker that `reach` allows.
async fn resolve(tracker: &Url, reach: Reach) -> Result<SocketAddr, TrackerError> {
    let port = tracker
        .port()
        .ok_or_else(|| TrackerError::new(TrackerErrorKind::Unsupported, "a udp tracker needs a port"))?;
    let found: Vec<SocketAddr> = match tracker.host() {
        Some(Host::Ipv4(v4)) => vec![SocketAddr::from((v4, port))],
        Some(Host::Ipv6(v6)) => vec![SocketAddr::from((v6, port))],
        Some(Host::Domain(name)) => tokio::net::lookup_host((name, port))
            .await
            .map_err(|_| unreachable("the tracker's name did not resolve"))?
            .collect(),
        None => {
            return Err(TrackerError::new(
                TrackerErrorKind::Unsupported,
                "a udp tracker needs a host",
            ));
        }
    };
    reach
        .allowed(found)
        .and_then(|mut kept| kept.next())
        .ok_or_else(not_public)
}

async fn bind(tracker: SocketAddr) -> Result<UdpSocket, TrackerError> {
    let local = if tracker.is_ipv6() {
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))
    } else {
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))
    };
    let socket = UdpSocket::bind(local)
        .await
        .map_err(|_| unreachable("no socket for the tracker"))?;
    // Only the tracker's datagrams arrive on a connected socket.
    socket
        .connect(tracker)
        .await
        .map_err(|_| unreachable("the tracker could not be reached"))?;
    Ok(socket)
}

/// Sends `request` and waits `wait` for the answer to `transaction`;
/// `None` when it does not come. Datagrams for other transactions are
/// passed over.
async fn exchange(
    client: &TrackerClient,
    socket: &UdpSocket,
    request: &[u8],
    transaction: u32,
    wait: std::time::Duration,
) -> Result<Option<Vec<u8>>, TrackerError> {
    socket
        .send(request)
        .await
        .map_err(|_| unreachable("the tracker could not be reached"))?;
    tokio::select! {
        biased;
        answer = answer_to(socket, transaction) => answer.map(Some),
        () = client.clock.sleep(wait) => Ok(None),
    }
}

async fn answer_to(socket: &UdpSocket, transaction: u32) -> Result<Vec<u8>, TrackerError> {
    let mut buffer = vec![0; udp::MAX_DATAGRAM_BYTES];
    loop {
        let length = socket
            .recv(&mut buffer)
            .await
            .map_err(|_| unreachable("the tracker refused the datagram"))?;
        let datagram = &buffer[..length];
        if datagram.get(4..8) == Some(&transaction.to_be_bytes()[..]) {
            return Ok(datagram.to_vec());
        }
    }
}

fn transaction_id() -> Result<u32, TrackerError> {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes)
        .map_err(|_| TrackerError::new(TrackerErrorKind::Unreachable, "no random source"))?;
    Ok(u32::from_ne_bytes(bytes))
}
