use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::api::{
    API_VERSION, ErrorKind, HelloParams, HelloResult, Request, Response, RpcError, Scope, frame_header,
    frame_len,
};
use bw_core::paths::{self, Endpoint};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

/// `None` is no answer at all.
pub type Answer = dyn Fn(&Request, &Path) -> Option<Response> + Send + Sync;

pub fn serve(data_dir: &Path, token: &str, answer: Arc<Answer>) -> PathBuf {
    let socket = record(data_dir, token);
    let listener = UnixListener::bind(&socket).expect("bind");
    let data_dir = data_dir.to_owned();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(answer_on(stream, data_dir.clone(), Arc::clone(&answer)));
        }
    });
    socket
}

/// Serves like `serve`, and after it answers `trigger`, pushes `events`,
/// as an engine sends them: frames with no id.
pub fn serve_pushing(
    data_dir: &Path,
    token: &str,
    answer: Arc<Answer>,
    trigger: &'static str,
    events: Vec<Request>,
) -> PathBuf {
    let socket = record(data_dir, token);
    let listener = UnixListener::bind(&socket).expect("bind");
    let data_dir = data_dir.to_owned();
    let events = Arc::new(events);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (data_dir, answer, events) = (data_dir.clone(), Arc::clone(&answer), Arc::clone(&events));
            tokio::spawn(answer_pushing(stream, data_dir, answer, trigger, events));
        }
    });
    socket
}

async fn answer_pushing(
    mut stream: UnixStream,
    data_dir: PathBuf,
    answer: Arc<Answer>,
    trigger: &'static str,
    events: Arc<Vec<Request>>,
) {
    while let Some(request) = request_on(&mut stream).await {
        let Some(response) = answer(&request, &data_dir) else {
            std::future::pending::<()>().await;
            return;
        };
        reply_on(&mut stream, &response).await;
        if request.method == trigger {
            for notification in events.iter() {
                notify_on(&mut stream, notification).await;
            }
        }
    }
}

async fn notify_on(stream: &mut UnixStream, notification: &Request) {
    let frame = serde_json::to_vec(notification).expect("a notification");
    stream
        .write_all(&frame_header(frame.len()).expect("a header"))
        .await
        .expect("write");
    stream.write_all(&frame).await.expect("write");
}

pub fn serve_closing(data_dir: &Path) -> PathBuf {
    let socket = record(data_dir, "t");
    let listener = UnixListener::bind(&socket).expect("bind");
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            drop(stream);
        }
    });
    socket
}

pub fn serve_dropping(data_dir: &Path) -> PathBuf {
    let socket = record(data_dir, "t");
    let listener = UnixListener::bind(&socket).expect("bind");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let Some(hello) = request_on(&mut stream).await else {
                continue;
            };
            reply_on(&mut stream, &welcome(&hello)).await;
            drop(request_on(&mut stream).await);
        }
    });
    socket
}

pub fn serve_dropping_reply(data_dir: &Path, method: &'static str, answer: Arc<Answer>) {
    let socket = record(data_dir, "t");
    let listener = UnixListener::bind(&socket).expect("bind");
    let data_dir = data_dir.to_owned();
    let is_dropped = Arc::new(AtomicBool::new(false));
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (answer, data_dir, is_dropped) =
                (Arc::clone(&answer), data_dir.clone(), Arc::clone(&is_dropped));
            tokio::spawn(async move {
                while let Some(request) = request_on(&mut stream).await {
                    let response = answer(&request, &data_dir).expect("an answer");
                    let is_first = request.method == method && !is_dropped.swap(true, Ordering::SeqCst);
                    if is_first {
                        return;
                    }
                    reply_on(&mut stream, &response).await;
                }
            });
        }
    });
}

fn record(data_dir: &Path, token: &str) -> PathBuf {
    std::fs::create_dir_all(data_dir).expect("create data dir");
    write_private(&paths::token(data_dir), token);
    let socket = data_dir.join("fake.sock");
    let record = Endpoint::Socket(socket.clone()).record().expect("a record");
    write_private(&paths::endpoint_record(data_dir), &record);
    socket
}

/// Private to this user, as a client reads none other. A file that exists
/// keeps its mode.
pub fn write_private(path: &Path, text: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .expect("open the file");
    file.write_all(text.as_bytes()).expect("write the file");
}

async fn answer_on(mut stream: UnixStream, data_dir: PathBuf, answer: Arc<Answer>) {
    while let Some(request) = request_on(&mut stream).await {
        let Some(response) = answer(&request, &data_dir) else {
            std::future::pending::<()>().await;
            return;
        };
        reply_on(&mut stream, &response).await;
    }
}

async fn request_on(stream: &mut UnixStream) -> Option<Request> {
    let mut header = [0; 4];
    stream.read_exact(&mut header).await.ok()?;
    let mut body = vec![0; frame_len(header).expect("a frame")];
    stream.read_exact(&mut body).await.expect("a body");
    Some(serde_json::from_slice(&body).expect("a request"))
}

async fn reply_on(stream: &mut UnixStream, response: &Response) {
    let reply = serde_json::to_vec(response).expect("a reply");
    stream
        .write_all(&frame_header(reply.len()).expect("a header"))
        .await
        .expect("write");
    stream.write_all(&reply).await.expect("write");
}

pub fn welcome(request: &Request) -> Response {
    let hello = HelloResult {
        version: API_VERSION,
        engine: "fake".into(),
        scope: Scope::Admin,
        methods: Vec::new(),
    };
    Response::success(request.id.clone(), serde_json::to_value(hello).expect("hello"))
}

/// Refuses every token but `current`, rotating the file to it as it does.
pub fn rotating_to(current: &'static str, then: Arc<Answer>) -> Arc<Answer> {
    Arc::new(move |request, data_dir| {
        if request.method != "api.hello" {
            return then(request, data_dir);
        }
        let params: HelloParams = serde_json::from_value(request.params.clone()).expect("hello params");
        if params.token == current {
            return Some(welcome(request));
        }
        write_private(&paths::token(data_dir), current);
        let refused = RpcError::new(ErrorKind::Unauthorized, "the token is not this engine's");
        Some(Response::failure(request.id.clone(), refused))
    })
}

/// So a test sees it got past the hello.
pub fn failing_with(message: &'static str) -> Arc<Answer> {
    Arc::new(move |request, _| {
        let failed = RpcError::new(ErrorKind::Internal, message);
        Some(Response::failure(request.id.clone(), failed))
    })
}
