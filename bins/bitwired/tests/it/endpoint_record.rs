//! Where `bitwired` records that it listens, so a client whose environment
//! is not the engine's (an ssh session without `XDG_RUNTIME_DIR`) finds it.

use crate::support;

use crate::support::{Daemon, client_info, command};
use bw_core::paths::{self, Endpoint};
use bw_rpc_client::{Client, location, read_token};

#[tokio::test]
async fn a_client_without_the_engines_runtime_folder_finds_it_by_the_record() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let runtime = dir.path().join("run");
    let mut bitwired = command(&config);
    bitwired.env("XDG_RUNTIME_DIR", &runtime);
    let daemon = Daemon::start(&mut bitwired);

    let record = std::fs::read_to_string(paths::endpoint_record(config.data_dir())).expect("a record");
    let recorded = Endpoint::from_record(&record).expect("an endpoint");
    let found = location::endpoint(config.data_dir()).expect("the record read");

    assert_eq!(found, recorded);
    assert_eq!(recorded, paths::endpoint(config.data_dir(), Some(&runtime)));
    let listening = match &recorded {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    };
    let by_record = "listening on the endpoint rpc.endpoint in the data folder records";
    assert!(daemon.said.contains(by_record), "{}", daemon.said);
    assert!(
        !daemon.said.contains(&listening),
        "named off a terminal: {}",
        daemon.said
    );
    let mut client = Client::connect(&found).await.expect("connect");
    let token = read_token(config.data_dir()).expect("token");
    client.hello(&token, client_info()).await.expect("hello");
}
