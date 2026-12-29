use std::time::Duration;

use bw_core::api::events::SUBSCRIBER_BUFFER;
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{ClockPort, DomainEvent, EventSink, RandomPort};
use bw_runtime::{BroadcastEvents, SystemRandom, TokioClock};
use bw_testkit::contract;
use tokio::sync::broadcast::error::TryRecvError;

#[tokio::test(start_paused = true)]
async fn tokio_clock_meets_the_contract() {
    contract::clock::run(&TokioClock).await;
}

/// The machine has been up for a while before any test runs; a clock that
/// read from the process's start, or not at all, would read zero.
#[test]
fn time_since_boot_is_read_from_the_system() {
    assert!(TokioClock.since_boot() > Duration::ZERO);
}

#[test]
fn system_random_draws_vary_within_unit_interval() {
    let first = SystemRandom.fraction();
    let second = SystemRandom.fraction();
    assert!((0.0..1.0).contains(&first));
    assert!((0.0..1.0).contains(&second));
    assert_ne!(first, second);
}

#[test]
fn broadcast_events_meet_the_contract() {
    let events = BroadcastEvents::new();
    let _slow_subscriber = events.subscribe();
    contract::events::run(&events);
}

#[tokio::test]
async fn every_subscriber_receives_each_event() {
    let events = BroadcastEvents::new();
    let mut first = events.subscribe();
    let mut second = events.subscribe();
    let added = DomainEvent::JobAdded {
        job: JobId::from_parts(1, 1),
        queue: QueueId::from_parts(1, 2),
    };

    events.publish(added.clone());

    assert_eq!(first.recv().await.expect("first"), added);
    assert_eq!(second.recv().await.expect("second"), added);
}

fn added(index: u128) -> DomainEvent {
    DomainEvent::JobAdded {
        job: JobId::from_parts(1, index),
        queue: QueueId::from_parts(1, 0),
    }
}

fn first_read_after(count: usize) -> Result<DomainEvent, TryRecvError> {
    let events = BroadcastEvents::new();
    let mut subscriber = events.subscribe();
    for index in 0..u128::try_from(count).expect("a small count") {
        events.publish(added(index));
    }
    subscriber.try_recv()
}

#[test]
fn a_subscriber_holds_the_documented_buffer_and_lags_one_past_it() {
    assert_eq!(first_read_after(SUBSCRIBER_BUFFER), Ok(added(0)));
    assert_eq!(
        first_read_after(SUBSCRIBER_BUFFER + 1),
        Err(TryRecvError::Lagged(1))
    );
}
