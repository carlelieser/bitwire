//! A network for the tracker tests. Names resolve as each test says, and
//! [`PUBLIC`] stands for this computer, so a tracker on loopback is
//! reached as a public one while every other address stays out of reach.

use std::collections::{HashMap, HashSet};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_adapter_http::{LookupPermit, TrackerNetwork, TrackerSocket};
use tokio::net::TcpStream;

use super::udp_tracker::UdpTracker;

pub const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 215, 14));

#[derive(Default)]
pub struct FakeNetwork {
    names: Mutex<HashMap<String, Vec<IpAddr>>>,
    held: Mutex<HashSet<String>>,
    lookups: Mutex<Vec<String>>,
    connects: Mutex<Vec<SocketAddr>>,
    trackers: Mutex<HashMap<SocketAddr, Arc<UdpTracker>>>,
    binds: Mutex<Vec<SocketAddr>>,
    /// The permits of held lookups, kept as a lookup that outlives its
    /// announce keeps its own.
    outliving: Mutex<Vec<LookupPermit>>,
}

impl FakeNetwork {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn name(&self, host: &str, addresses: &[IpAddr]) {
        lock(&self.names).insert(host.to_owned(), addresses.to_vec());
    }

    pub fn hold(&self, host: &str) {
        lock(&self.held).insert(host.to_owned());
    }

    /// Ends every held lookup's hold on its permit, as the system call it
    /// stands for returning would; the lookups themselves never answer.
    pub fn release(&self) {
        lock(&self.outliving).clear();
    }

    pub fn serve_udp(&self, tracker: Arc<UdpTracker>) {
        lock(&self.trackers).insert(tracker.address(), tracker);
    }

    pub fn lookups(&self) -> Vec<String> {
        lock(&self.lookups).clone()
    }

    pub fn connects(&self) -> Vec<SocketAddr> {
        lock(&self.connects).clone()
    }

    pub fn binds(&self) -> Vec<SocketAddr> {
        lock(&self.binds).clone()
    }
}

#[async_trait]
impl TrackerNetwork for FakeNetwork {
    async fn lookup(&self, host: &str, port: u16, permit: LookupPermit) -> io::Result<Vec<SocketAddr>> {
        lock(&self.lookups).push(host.to_owned());
        if lock(&self.held).contains(host) {
            lock(&self.outliving).push(permit);
            std::future::pending::<()>().await;
        }
        let names = lock(&self.names);
        let found = names
            .get(host)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        Ok(found
            .iter()
            .map(|address| SocketAddr::new(*address, port))
            .collect())
    }

    async fn connect(&self, address: SocketAddr) -> io::Result<TcpStream> {
        lock(&self.connects).push(address);
        if address.ip() != PUBLIC {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        TcpStream::connect((Ipv4Addr::LOCALHOST, address.port())).await
    }

    async fn bind(&self, tracker: SocketAddr) -> io::Result<Box<dyn TrackerSocket>> {
        lock(&self.binds).push(tracker);
        let served = lock(&self.trackers).get(&tracker).cloned();
        let served = served.ok_or_else(|| io::Error::from(io::ErrorKind::AddrNotAvailable))?;
        Ok(Box::new(served.socket()))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().expect("fake network lock")
}
