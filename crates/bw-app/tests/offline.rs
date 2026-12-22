//! A network failure while the machine is offline uses none of a job's
//! retries (FEATURES F-2.3). Time is paused, so a minute-long outage
//! takes no time.

mod support;

use std::sync::Arc;
use std::time::Duration;

use bw_app::Settings;
use bw_core::job::{JobErrorKind, State};
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, DomainEvent, Retry};
use support::quiet_host::{GATE, add, at, complete, requests_to, settings, start_with};
use support::{BLOCK, Fixture, GatedProtocol, PausedClock, URL};

const OUTAGE: Duration = Duration::from_secs(60);

fn unreachable() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "network is unreachable")
}

/// One retry per source, so a second counted failure fails the job.
fn one_retry() -> Settings {
    Settings {
        max_attempts: 1,
        ..settings()
    }
}

fn has_waited(fixture: &Fixture) -> bool {
    fixture.events.events().into_iter().any(|event| {
        matches!(
            event,
            DomainEvent::JobState {
                current: State::Waiting,
                ..
            }
        )
    })
}

#[tokio::test(start_paused = true)]
async fn an_outage_consumes_no_attempts() {
    let clock = Arc::new(PausedClock::default());
    let (fixture, breaking) = start_with(one_retry(), GatedProtocol::open(), clock).await;
    fixture.net_env.set_online(false);
    breaking.fail_next_probe_of(URL, unreachable());
    breaking.fail_next_probe_of(URL, unreachable());
    let id = add(&fixture, URL).await;

    let waiting = fixture.wait_for_state(id, State::Waiting).await;
    tokio::time::sleep(OUTAGE).await;
    let probes_during = requests_to(&breaking, URL).len();
    fixture.net_env.set_online(true);
    complete(&fixture, &[id]).await;

    assert_eq!(
        waiting.retry_at, None,
        "no time is known while the network is down"
    );
    assert_eq!(probes_during, 1, "no request while offline");
    let logged = fixture.logged(id).await;
    assert!(logged.contains(&LogEvent::Offline), "{logged:?}");
}

#[tokio::test(start_paused = true)]
async fn a_network_failure_while_online_uses_an_attempt() {
    let clock = Arc::new(PausedClock::default());
    let (fixture, breaking) = start_with(one_retry(), GatedProtocol::open(), clock).await;
    for _ in 0..3 {
        breaking.fail_next_probe_of(URL, unreachable());
    }
    let id = add(&fixture, URL).await;

    let failed = fixture.wait_for(id, |job| job.state.is_terminal()).await;

    assert!(matches!(failed.state, State::Failed(_)), "{failed:?}");
}

#[tokio::test(start_paused = true)]
async fn a_connection_failing_offline_is_retried_without_failing_the_attempt() {
    let no_retries = Settings {
        max_attempts: 0,
        ..settings()
    };
    let protocol = GatedProtocol::gated_at(GATE);
    let (fixture, breaking) = start_with(no_retries, protocol, Arc::new(PausedClock::default())).await;
    fixture.net_env.set_online(false);
    breaking.break_streams_of(URL, at(BLOCK, unreachable()));
    add(&fixture, URL).await;

    fixture
        .until("the broken range reopened", || {
            let opens = requests_to(&breaking, URL).into_iter();
            opens.filter(|request| !request.is_probe).count() >= 3
        })
        .await;

    assert!(
        !has_waited(&fixture),
        "the attempt failed instead of the connection retrying"
    );
}
