use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{DomainEvent, EventSink};
use bw_runtime::{BroadcastEvents, TokioClock};
use bw_testkit::contract;

#[tokio::test(start_paused = true)]
async fn tokio_clock_meets_the_contract() {
    contract::clock::run(&TokioClock).await;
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
