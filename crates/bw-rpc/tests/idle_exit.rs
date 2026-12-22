//! Idle exit through `serve`: each accepted connection is a client, and
//! once the engine has had none and no work for `engine.idle_exit` (10
//! minutes by default), serving stops as `engine.shutdown` stops it and no
//! connection is accepted after.

mod support;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use bw_rpc::{Accept, Connection, serve};
use support::server;
use tokio::io::DuplexStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

const GRACE: Duration = Duration::from_secs(10 * 60);
/// Longer than any wait here, on paused time, which moves only once every
/// task waits.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

/// Connections handed over in memory; none come once the test lets go.
struct Pipes(mpsc::Receiver<DuplexStream>);

impl Accept for Pipes {
    async fn accept(&mut self) -> io::Result<Box<dyn Connection>> {
        match self.0.recv().await {
            Some(stream) => Ok(Box::new(stream)),
            None => std::future::pending().await,
        }
    }
}

struct Serving {
    connect: mpsc::Sender<DuplexStream>,
    task: JoinHandle<()>,
    stopped: tokio::sync::watch::Receiver<bool>,
}

async fn serving() -> Serving {
    let config = server(Arc::default(), Arc::default()).await;
    let stopped = config.shutdown.subscribe();
    let (connect, accepted) = mpsc::channel(1);
    let task = tokio::spawn(serve(Pipes(accepted), config));
    Serving {
        connect,
        task,
        stopped,
    }
}

impl Serving {
    /// Connects a client, which stays until the returned end is dropped.
    async fn connect(&self) -> Result<DuplexStream, &'static str> {
        let (client, server) = tokio::io::duplex(1024);
        self.connect.send(server).await.map_err(|_| "refused")?;
        Ok(client)
    }

    async fn stops_at(&mut self) -> Instant {
        let ended = timeout(PATIENCE, &mut self.task).await;
        ended.expect("serving stops").expect("serving does not panic");
        Instant::now()
    }
}

#[tokio::test(start_paused = true)]
async fn serving_stops_as_asked_once_idle_for_the_grace_and_refuses_clients_after() {
    let start = Instant::now();
    let mut serving = serving().await;

    let stopped_at = serving.stops_at().await;

    assert_eq!(stopped_at - start, GRACE);
    assert!(
        *serving.stopped.borrow(),
        "the stop was not asked as engine.shutdown asks it"
    );
    assert_eq!(serving.connect().await.err(), Some("refused"));
}

#[tokio::test(start_paused = true)]
async fn a_connection_holds_serving_and_its_closing_starts_the_grace() {
    let start = Instant::now();
    let mut serving = serving().await;
    let client = serving.connect().await.expect("accepted");

    sleep(GRACE * 3).await;
    assert!(!serving.task.is_finished(), "stopped with a client connected");
    drop(client);

    assert_eq!(serving.stops_at().await - start, GRACE * 4);
}
