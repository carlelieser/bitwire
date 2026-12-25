//! Where a client looks for the engine of a data folder (ARCHITECTURE §8.2).
#![cfg(unix)]

use bw_core::paths::{self, Endpoint};
use bw_rpc_client::location;
use tokio::net::UnixListener;

#[tokio::test]
async fn a_record_nothing_listens_on_gives_way_to_the_computed_endpoint() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).expect("create data dir");
    let stale = Endpoint::Socket(data.join("stale.sock"));
    let record = stale.record().expect("a record");
    crate::support::write_private(&paths::endpoint_record(&data), &record);
    let computed = paths::endpoint(&data, location::surroundings().runtime_dir.as_deref());
    let Endpoint::Socket(socket) = &computed else {
        panic!("a socket on Unix");
    };
    std::fs::create_dir_all(socket.parent().expect("a folder")).expect("create socket folder");
    let listener = UnixListener::bind(socket).expect("bind");

    let connected = location::connect(&data).await;

    assert!(connected.is_ok(), "{:?}", connected.err());
    assert_eq!(
        location::endpoints(&data).expect("the record read"),
        vec![stale, computed.clone()]
    );
    drop(listener);
    std::fs::remove_file(socket).expect("remove socket");
}
