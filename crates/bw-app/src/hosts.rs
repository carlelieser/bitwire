use bw_core::locator::Locator;
use bw_core::ports::{HostProfile, StateWrite};
use bw_core::time::Timestamp;

use crate::engine::Shared;

const PROFILE_LIFETIME_SECONDS: i64 = 30 * 24 * 60 * 60;

pub(crate) fn key(locator: &Locator) -> Option<String> {
    let Locator::Url(url) = locator else {
        return None;
    };
    let host = url.host_str()?;
    let port = url.port_or_known_default()?;
    Some(format!("{}://{host}:{port}", url.scheme()))
}

pub(crate) async fn learned_connections(shared: &Shared, host: &str) -> Option<usize> {
    // A profile only tunes the start; without one the job uses the maximum.
    let profile = shared.jobs.state.host_profile(host).await.ok().flatten()?;
    let age = shared.jobs.clock.wall().0 - profile.updated_at.0;
    (age <= PROFILE_LIFETIME_SECONDS).then_some(usize::from(profile.connections))
}

pub(crate) async fn remember(shared: &Shared, host: &str, connections: usize) {
    let profile = HostProfile {
        connections: u16::try_from(connections).unwrap_or(u16::MAX),
        updated_at: Timestamp(shared.jobs.clock.wall().0),
    };
    let write = StateWrite::PutHostProfile {
        host: host.to_owned(),
        profile,
    };
    // The profile is a hint for the next download; losing one costs only tuning time.
    drop(shared.jobs.commit(vec![write]).await);
}
