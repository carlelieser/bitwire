use bw_app::views::{ViewOutbound, ViewQuery};
use bw_core::ports::{DomainEvent, JobMatch};
use tokio::sync::mpsc;

use super::view_actor::{Setup, Viewed, start};
use super::view_jobs::{by_name, id, lettered};
use super::within;

pub fn only_of(numbers: &[u64]) -> ViewQuery {
    let filter = JobMatch {
        ids: numbers.iter().map(|number| id(*number)).collect(),
        ..JobMatch::default()
    };
    ViewQuery { filter, ..by_name() }
}

pub async fn turns_held(backlog: usize) -> (Viewed, Vec<Viewed>) {
    let setup = Setup {
        backlog,
        ..Setup::new(lettered(3).records().to_vec(), only_of(&[1]), (0, 3))
    };
    let mut first = start(setup).await;
    first.opened().await;
    first.state.hold_lists();
    let mut holding = Vec::new();
    for _ in 0..4 {
        holding.push(first.beside(only_of(&[1]), (0, 3), 8).await);
    }
    assert_eq!(first.state.reads_held(), 4);
    (first, holding)
}

pub fn tell_updated(viewed: &Viewed, number: u64, count: usize) {
    for _ in 0..count {
        viewed.tell(DomainEvent::JobUpdated {
            job: id(number),
            has_moved: false,
        });
    }
}

pub async fn sent_until_ended(sent: &mut mpsc::Receiver<ViewOutbound>) -> Vec<ViewOutbound> {
    let mut messages = Vec::new();
    loop {
        match within(sent.recv()).await {
            Some(Some(message)) => messages.push(message),
            Some(None) => return messages,
            None => panic!("the view never ended, after {messages:?}"),
        }
    }
}
