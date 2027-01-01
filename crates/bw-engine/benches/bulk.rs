//! Each command but `job.restore` takes 100 batches, each one hold of the
//! jobs lock.

#[cfg(unix)]
fn main() {
    unix::run();
}

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Instant;

    use bw_core::api::{frame_header, frame_len};
    use bw_core::ids::JobId;
    use bw_core::job::State;
    use bw_core::paths::{self, Endpoint};
    use bw_core::ports::{JobRecord, JobScheduling, JobSource, JobStatus, StatePort, StateWrite};
    use bw_engine::{Engine, EngineConfig, NoPolicy};
    use bw_store_sqlite::SqliteStore;
    use bw_testkit::bench;
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixStream;

    const JOBS: u64 = 100_000;

    struct Client {
        stream: UnixStream,
        next: u64,
    }

    impl Client {
        async fn call(&mut self, method: &str, params: Value) -> Value {
            self.next += 1;
            let request = json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
            let body = serde_json::to_vec(&request).expect("request");
            let header = frame_header(body.len()).expect("frame");
            self.stream.write_all(&header).await.expect("write");
            self.stream.write_all(&body).await.expect("write");
            loop {
                let mut header = [0; 4];
                self.stream.read_exact(&mut header).await.expect("read");
                let mut body = vec![0; frame_len(header).expect("frame")];
                self.stream.read_exact(&mut body).await.expect("read");
                let message: Value = serde_json::from_slice(&body).expect("JSON");
                if message.get("id") == Some(&json!(self.next)) {
                    return message["result"].clone();
                }
            }
        }
    }

    async fn connect(data_dir: &Path, engine: &Engine) -> Client {
        let Endpoint::Socket(socket) = engine.endpoint() else {
            unreachable!("a Unix engine listens on a socket");
        };
        let token = std::fs::read_to_string(paths::token(data_dir)).expect("token");
        let mut client = Client {
            stream: UnixStream::connect(socket).await.expect("connect"),
            next: 0,
        };
        let hello =
            json!({ "token": token.trim(), "client": { "name": "bench", "version": "0" }, "versions": [1] });
        client.call("api.hello", hello).await;
        client
    }

    fn copies(template: &JobRecord) -> Vec<StateWrite> {
        let copy = |n: u64| JobRecord {
            id: JobId::from_parts(n, u128::from(n)),
            source: JobSource {
                name: format!("file-{n}.iso"),
                ..template.clone().source
            },
            scheduling: JobScheduling {
                position: i64::try_from(n).expect("small"),
                ..template.clone().scheduling
            },
            status: JobStatus {
                state: State::Queued,
                ..template.clone().status
            },
            ..template.clone()
        };
        (1..=JOBS).map(copy).map(StateWrite::put_job).collect()
    }

    async fn timed(client: &mut Client, method: &str, params: Value) -> Value {
        let started = Instant::now();
        let result = client.call(method, params).await;
        let millis = started.elapsed().as_secs_f64() * 1e3;
        bench::report(&format!("bulk/{method}_100k"), millis, "ms");
        result
    }

    pub fn run() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let dir = tempfile::tempdir().expect("temp dir");
        let data_dir = dir.path().join("data");
        let config = || EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
        runtime.block_on(async {
            let engine = Engine::start(config()).await.expect("start");
            let mut client = connect(&data_dir, &engine).await;
            let queue = client
                .call("queue.create", json!({ "name": "Held", "maxActive": 1 }))
                .await["id"]
                .clone();
            client.call("queue.pause", json!({ "id": queue })).await;
            let params =
                json!({ "inputs": ["https://example.invalid/file.iso"], "options": { "queue": queue } });
            let id: JobId = client.call("job.add", params).await["jobs"][0]["id"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .expect("id");
            engine.shutdown().await;
            let store = SqliteStore::open(&paths::database(&data_dir)).expect("store");
            let template = store.job(id).await.expect("read").expect("job");
            store.commit(copies(&template)).await.expect("seed");
            drop(store);
            let engine = Engine::start(config()).await.expect("restart");
            let mut client = connect(&data_dir, &engine).await;
            let ids: Vec<String> = (1..=JOBS)
                .map(|n| JobId::from_parts(n, u128::from(n)).to_string())
                .collect();
            timed(&mut client, "job.pause", json!({ "ids": ids })).await;
            timed(&mut client, "job.resume", json!({ "ids": ids })).await;
            let removal = json!({ "ids": ids, "deleteData": false, "expect": "unfinished" });
            let removed = timed(&mut client, "job.remove", removal).await;
            timed(&mut client, "job.restore", json!({ "undo": removed["undo"] })).await;
            engine.shutdown().await;
        });
    }
}
