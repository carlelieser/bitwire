//! Stopping: `serve` returns only once its connections are done, because
//! the process ends right after it.
#![cfg(unix)]

mod support;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use bw_core::api::frame_header;
use bw_core::paths::Endpoint;
use bw_rpc::{Listener, serve};
use serde_json::{Value, json};
use support::{TOKEN, hello, server};

/// Serves `socket` until a client stops it, then keeps the frozen runtime
/// until `checked`, so nothing a connection still owes can go out late.
fn serve_until_stopped(socket: PathBuf, ready: &mpsc::Sender<()>, checked: &mpsc::Receiver<()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let config = server(Arc::default(), Arc::default()).await;
        let listener = Listener::bind(&Endpoint::Socket(socket)).expect("bind");
        ready.send(()).expect("the test waits");
        serve(listener, config).await;
    });
    checked.recv().expect("the test checks");
}

fn connect(socket: &Path) -> UnixStream {
    let mut stream = UnixStream::connect(socket).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let greeting = call(&mut stream, "api.hello", &hello(TOKEN, &[1])).expect("hello");
    assert!(greeting["error"].is_null(), "{greeting}");
    stream
}

fn call(stream: &mut UnixStream, method: &str, params: &Value) -> std::io::Result<Value> {
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    stream.write_all(&frame_header(request.len()).expect("header"))?;
    stream.write_all(request.as_bytes())?;
    let mut header = [0; 4];
    stream.read_exact(&mut header)?;
    let mut response = vec![0; u32::from_be_bytes(header) as usize];
    stream.read_exact(&mut response)?;
    Ok(serde_json::from_slice(&response).expect("JSON"))
}

#[test]
fn every_connection_is_answered_and_closed_before_serving_ends() {
    let socket = std::env::temp_dir()
        .join(format!("bw-rpc-{}", std::process::id()))
        .join("rpc.sock");
    let (ready, is_ready) = mpsc::channel();
    let (checked, is_checked) = mpsc::channel();
    let serving = std::thread::spawn({
        let socket = socket.clone();
        move || serve_until_stopped(socket, &ready, &is_checked)
    });
    is_ready.recv().expect("the server starts");
    let mut idle = connect(&socket);
    let mut client = connect(&socket);

    let answer = call(&mut client, "engine.shutdown", &Value::Null).expect("an answer");

    assert!(answer["error"].is_null(), "{answer}");
    for stream in [&mut client, &mut idle] {
        assert_eq!(stream.read(&mut [0]).expect("closed, not left open"), 0);
    }
    checked.send(()).expect("the server waits");
    serving.join().expect("serving ends");
    let folder = socket.parent().expect("a folder");
    std::fs::remove_dir_all(folder).expect("remove the test folder");
}
