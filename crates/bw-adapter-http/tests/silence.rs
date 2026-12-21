//! A server that sends nothing fails its request once the read timeout
//! passes, counted on the engine's clock from the last bytes. The manual
//! clock decides when time passes and the fault server's gates when bytes
//! flow, so each check lands at an exact moment of fake time.

use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ByteStream, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{Fault, FaultServer, Gate, Resource};

const PATH: &str = "/files/silent.bin";
/// The fault server's frame size: one gate release lets this many bytes out.
const FRAME: usize = 1024;
const FRAMES: usize = 16;
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const JUST_UNDER: Duration = READ_TIMEOUT
    .checked_sub(Duration::from_nanos(1))
    .expect("positive");

struct Silent {
    server: FaultServer,
    clock: Arc<ManualClock>,
    port: HttpProtocol,
    body: Vec<u8>,
}

impl Silent {
    async fn serving(fault: Fault) -> Self {
        let server = FaultServer::start().await;
        let body: Vec<u8> = (0..FRAME * FRAMES).map(|index| (index % 251) as u8).collect();
        server.serve(PATH, Resource::new(body.clone()));
        server.inject(PATH, fault);
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let port = HttpProtocol::new(clock.clone()).expect("client builds");
        Self {
            server,
            clock,
            port,
            body,
        }
    }

    fn request(&self, read_timeout: Option<Duration>) -> RangeRequest {
        let source = SourceRef {
            id: SourceId::from_parts(1, 1),
            resource: ResourceId::from_parts(1, 2),
            locator: Locator::Url(self.server.url(PATH)),
            state: None,
        };
        RangeRequest {
            source,
            context: RequestContext::default(),
            options: RequestOptions {
                read_timeout,
                ..RequestOptions::default()
            },
            range: 0..self.body.len() as u64,
            validator: None,
        }
    }

    async fn open(&self) -> Box<dyn ByteStream> {
        let request = self.request(Some(READ_TIMEOUT));
        let Ok(stream) = self.port.open(request).await else {
            panic!("the headers arrive while the clock stands still");
        };
        stream
    }
}

/// Polls `future` once: what it yields, if it is ready.
async fn poll_once<F: Future>(future: &mut Pin<&mut F>) -> Poll<F::Output> {
    poll_fn(|context| Poll::Ready(future.as_mut().poll(context))).await
}

fn silent_failure<T>(polled: Poll<Result<T, ProtocolError>>) -> AdapterFailure {
    match polled {
        Poll::Ready(Err(ProtocolError::Failed(failure))) => failure,
        Poll::Ready(Ok(_)) => panic!("the request succeeded"),
        Poll::Ready(Err(ProtocolError::NeedsInput(_))) => panic!("http never asks for input"),
        Poll::Pending => panic!("the request still waits"),
    }
}

fn assert_timed_out(failure: &AdapterFailure) {
    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.retry, Retry::Transient);
    assert_eq!(failure.message, "127.0.0.1 sent nothing for 30s");
}

/// Reads until `total` bytes have arrived, while the clock stands still.
async fn read_to(stream: &mut Box<dyn ByteStream>, received: &mut Vec<u8>, total: usize) {
    while received.len() < total {
        let chunk = stream.next_chunk().await.ok().flatten().expect("bytes arrive");
        received.extend_from_slice(&chunk);
    }
}

#[tokio::test]
async fn a_body_that_goes_silent_fails_at_the_read_timeout_and_not_before() {
    let gate = Gate::new();
    let silent = Silent::serving(Fault::Held {
        after: 4 * FRAME as u64,
        gate,
    })
    .await;
    let mut stream = silent.open().await;
    let mut received = Vec::new();
    read_to(&mut stream, &mut received, 4 * FRAME).await;

    let mut next = pin!(stream.next_chunk());
    assert!(poll_once(&mut next).await.is_pending());
    silent.clock.advance(JUST_UNDER);
    assert!(poll_once(&mut next).await.is_pending(), "not yet timed out");
    silent.clock.advance(Duration::from_nanos(1));

    assert_timed_out(&silent_failure(poll_once(&mut next).await));
    assert_eq!(received, silent.body[..4 * FRAME]);
}

#[tokio::test]
async fn a_server_that_never_answers_fails_at_the_read_timeout_and_not_before() {
    let silent = Silent::serving(Fault::HeldHeaders(Gate::new())).await;

    let mut open = pin!(silent.port.open(silent.request(Some(READ_TIMEOUT))));
    assert!(poll_once(&mut open).await.is_pending());
    silent.clock.advance(JUST_UNDER);
    assert!(poll_once(&mut open).await.is_pending(), "not yet timed out");
    silent.clock.advance(Duration::from_nanos(1));

    assert_timed_out(&silent_failure(poll_once(&mut open).await));
}

#[tokio::test]
async fn a_body_with_bytes_inside_every_timeout_never_times_out() {
    let gate = Gate::new();
    let held = Fault::Held {
        after: 0,
        gate: gate.clone(),
    };
    let silent = Silent::serving(held).await;
    let mut stream = silent.open().await;
    let mut received = Vec::new();

    for frame in 1..=FRAMES {
        let chunk = {
            let mut next = pin!(stream.next_chunk());
            assert!(poll_once(&mut next).await.is_pending());
            silent.clock.advance(JUST_UNDER);
            assert!(
                poll_once(&mut next).await.is_pending(),
                "frame {frame} not yet timed out"
            );
            gate.release(1);
            next.await.ok().flatten().expect("the released frame arrives")
        };
        received.extend_from_slice(&chunk);
        read_to(&mut stream, &mut received, frame * FRAME).await;
    }

    assert_eq!(silent.clock.elapsed(), JUST_UNDER * FRAMES as u32);
    assert!(matches!(stream.next_chunk().await, Ok(None)));
    assert_eq!(received, silent.body);
}

#[tokio::test]
async fn a_request_without_a_read_timeout_waits_however_long_the_server_is_silent() {
    let silent = Silent::serving(Fault::HeldHeaders(Gate::new())).await;

    let mut open = pin!(silent.port.open(silent.request(None)));
    assert!(poll_once(&mut open).await.is_pending());
    silent.clock.advance(Duration::from_secs(86_400));

    assert!(poll_once(&mut open).await.is_pending());
    assert!(silent.clock.sleepers().is_empty(), "nothing waits on the clock");
}
