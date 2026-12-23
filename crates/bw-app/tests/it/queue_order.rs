mod support;

use std::sync::Arc;

use bw_app::{AppError, Engine, NewQueue, QueuePlacement};
use bw_core::ids::QueueId;
use bw_core::ports::{DomainEvent, QueueRecord};
use bw_testkit::fakes::MemoryState;
use support::{Fixture, GatedProtocol};

async fn create(engine: &Engine, name: &str) -> QueueRecord {
    let new = NewQueue {
        name: name.to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    engine.create_queue(new).await.expect("create")
}

async fn names(engine: &Engine) -> Vec<String> {
    let queues = engine.queues().await.expect("queues");
    queues.into_iter().map(|queue| queue.name).collect()
}

fn listed(queues: &[QueueRecord]) -> Vec<&str> {
    queues.iter().map(|queue| queue.name.as_str()).collect()
}

/// The default queue and three more, created A, B, C.
async fn three(fixture: &Fixture) -> [QueueId; 3] {
    let engine = &fixture.engine;
    let a = create(engine, "A").await.id;
    let b = create(engine, "B").await.id;
    let c = create(engine, "C").await.id;
    [a, b, c]
}

#[tokio::test(start_paused = true)]
async fn new_queues_list_after_the_others() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let [_, b, _] = three(&fixture).await;
    let engine = &fixture.engine;
    engine.move_queue(b, QueuePlacement::Top).await.expect("move");

    create(engine, "D").await;

    assert_eq!(names(engine).await, ["Default", "B", "A", "C", "D"]);
}

#[tokio::test(start_paused = true)]
async fn a_queue_moves_first_last_or_before_another_with_the_default_first() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let [a, b, c] = three(&fixture).await;
    let engine = &fixture.engine;

    let moved = engine.move_queue(c, QueuePlacement::Top).await.expect("top");
    assert_eq!(listed(&moved), ["Default", "C", "A", "B"]);

    let moved = engine
        .move_queue(c, QueuePlacement::Bottom)
        .await
        .expect("bottom");
    assert_eq!(listed(&moved), ["Default", "A", "B", "C"]);

    let moved = engine
        .move_queue(a, QueuePlacement::Before(c))
        .await
        .expect("before");
    assert_eq!(listed(&moved), ["Default", "B", "A", "C"]);
    assert_eq!(
        names(&fixture.engine).await,
        listed(&moved),
        "queues lists the same order"
    );

    let moved = engine
        .move_queue(c, QueuePlacement::Before(b))
        .await
        .expect("before");
    assert_eq!(listed(&moved), ["Default", "C", "B", "A"]);
}

#[tokio::test(start_paused = true)]
async fn each_queue_whose_place_changed_is_announced() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let [a, b, c] = three(&fixture).await;
    let before = fixture.events.events().len();

    fixture
        .engine
        .move_queue(b, QueuePlacement::Before(a))
        .await
        .expect("move");

    let changed: Vec<QueueId> = fixture.events.events()[before..]
        .iter()
        .filter_map(|event| match event {
            DomainEvent::QueueChanged { queue } => Some(*queue),
            _ => None,
        })
        .collect();
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert!(changed.contains(&a) && changed.contains(&b) && !changed.contains(&c));
}

#[tokio::test(start_paused = true)]
async fn the_default_queue_stays_first_and_bad_moves_change_nothing() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let [a, _, _] = three(&fixture).await;
    let engine = &fixture.engine;
    let default = engine.default_queue();
    let unknown = QueueId::from_parts(1, 99);

    let refused = [
        engine.move_queue(default, QueuePlacement::Bottom).await,
        engine.move_queue(a, QueuePlacement::Before(default)).await,
        engine.move_queue(a, QueuePlacement::Before(a)).await,
    ];
    for result in refused {
        assert!(matches!(result, Err(AppError::InvalidInput(_))), "{result:?}");
    }
    let unknown_target = engine.move_queue(a, QueuePlacement::Before(unknown)).await;
    assert!(matches!(unknown_target, Err(AppError::UnknownQueue(id)) if id == unknown));
    let unknown_queue = engine.move_queue(unknown, QueuePlacement::Top).await;
    assert!(matches!(unknown_queue, Err(AppError::UnknownQueue(id)) if id == unknown));
    assert_eq!(names(engine).await, ["Default", "A", "B", "C"]);
}

#[tokio::test(start_paused = true)]
async fn the_order_survives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let [a, _, c] = three(&fixture).await;
    fixture
        .engine
        .move_queue(c, QueuePlacement::Before(a))
        .await
        .expect("move");
    drop(fixture);

    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;

    assert_eq!(names(&restarted.engine).await, ["Default", "C", "A", "B"]);
}
