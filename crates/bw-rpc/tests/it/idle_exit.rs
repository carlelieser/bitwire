//! Idle exit through `serve`: each accepted connection is a client, and
//! once the engine has had none and no work for `engine.idle_exit` (10
//! minutes by default), serving stops as `engine.shutdown` stops it and no
//! connection is accepted after.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use crate::support::raw::send;
use crate::support::{TOKEN, hello, server};
use bw_rpc::{Accept, Connection, serve};
use tokio::io::{AsyncReadExt, DuplexStream};
use tokio::sync::{mpsc, watch};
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
async fn a_greeted_connection_holds_serving_and_its_closing_starts_the_grace() {
    let start = Instant::now();
    let mut serving = serving().await;
    let mut client = serving.connect().await.expect("accepted");
    send(&mut client, "api.hello", hello(TOKEN, &[1])).await;

    sleep(GRACE * 3).await;
    assert!(!serving.task.is_finished(), "stopped with a client connected");
    drop(client);

    assert_eq!(serving.stops_at().await - start, GRACE * 4);
}

/// A listener that hands no connection over: one the test connects waits
/// in its backlog, connected as far as its client can tell, until the
/// listener closes. Records whether the stop was asked when it closed.
struct Backlog {
    _waiting: mpsc::Receiver<DuplexStream>,
    stopped: watch::Receiver<bool>,
    was_stopped_when_closed: watch::Sender<Option<bool>>,
}

impl Accept for Backlog {
    async fn accept(&mut self) -> io::Result<Box<dyn Connection>> {
        std::future::pending().await
    }
}

impl Drop for Backlog {
    fn drop(&mut self) {
        let was_stopped = *self.stopped.borrow();
        self.was_stopped_when_closed.send_replace(Some(was_stopped));
    }
}

/// The connection is never accepted, so never counted: the engine decides
/// it is idle with it waiting, as with one that arrives after the final
/// count.
#[tokio::test(start_paused = true)]
async fn a_connection_never_accepted_is_closed_and_the_listener_goes_before_the_stop() {
    let config = server(Arc::default(), Arc::default()).await;
    let mut stopped = config.shutdown.subscribe();
    let (connect, waiting) = mpsc::channel(1);
    let closed = watch::Sender::new(None);
    let backlog = Backlog {
        _waiting: waiting,
        stopped: config.shutdown.subscribe(),
        was_stopped_when_closed: closed.clone(),
    };
    let task = tokio::spawn(serve(backlog, config));
    sleep(GRACE / 2).await;
    let (mut client, engine_end) = tokio::io::duplex(1024);
    connect.send(engine_end).await.expect("in the backlog");

    let asked = timeout(PATIENCE, stopped.wait_for(|is_set| *is_set)).await;
    asked
        .expect("the idle engine asked to stop")
        .expect("the flag outlives the wait");

    assert_eq!(
        *closed.borrow(),
        Some(false),
        "the stop was asked before the listener closed"
    );
    let read = client.read(&mut [0; 1]).await.expect("read");
    assert_eq!(read, 0, "the waiting connection was left open");
    timeout(PATIENCE, task)
        .await
        .expect("serving stops")
        .expect("serving does not panic");
}
