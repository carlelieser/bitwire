//! `StatePort` host profiles: what was learned about a host reads back, and
//! a later profile replaces it.

use bw_core::ports::{HostProfile, StatePort, StateWrite};
use bw_core::time::Timestamp;

const HOST: &str = "https://example.com:443";

pub async fn run(state: &dyn StatePort) {
    assert_eq!(read(state).await, None, "an unknown host has no profile");

    for (connections, at) in [(6, 10), (3, 20)] {
        let profile = HostProfile {
            connections,
            updated_at: Timestamp(at),
        };
        let write = StateWrite::PutHostProfile {
            host: HOST.to_owned(),
            profile,
        };
        state.commit(vec![write]).await.expect("commit");
        assert_eq!(
            read(state).await,
            Some(profile),
            "the latest profile reads back exactly"
        );
    }
    let other = state
        .host_profile("https://example.com:8443")
        .await
        .expect("read");
    assert_eq!(other, None, "a port is part of the host");
}

async fn read(state: &dyn StatePort) -> Option<HostProfile> {
    state.host_profile(HOST).await.expect("read")
}
