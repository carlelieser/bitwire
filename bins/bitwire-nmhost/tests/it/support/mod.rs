//! The host's tests: a fake engine over in-memory pipes, a temporary data
//! folder with the capture token, and a launcher that records its routes.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bitwire_nmhost::caller::Caller;
use bitwire_nmhost::open;
use bitwire_nmhost::relay::{Exit, Host};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::task::JoinHandle;

use fake_engine::FakeEngine;

pub mod fake_engine;

pub use bw_integrate::browser::{CHROMIUM_ID, FIREFOX_ID};

pub const TOKEN: &str = "0123456789abcdef";
pub const ENGINE_VERSION: &str = "9.9.9";
pub const CHROMIUM_ORIGIN: &str = "chrome-extension://ddidigbhgbhojngjhfgjbeamahpablfc/";

pub struct Setup {
    pub dir: tempfile::TempDir,
    pub engine: Arc<FakeEngine>,
    pub routes: Arc<Mutex<Vec<String>>>,
    pub launch: open::Launch,
}

impl Setup {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        owner_only(dir.path());
        write_token(dir.path());
        let engine = Arc::new(FakeEngine::new());
        let routes = Arc::new(Mutex::new(Vec::new()));
        let launch: open::Launch = {
            let routes = Arc::clone(&routes);
            Arc::new(move |route: &str| {
                routes.lock().expect("routes lock").push(route.to_owned());
                Ok(())
            })
        };
        Self {
            dir,
            engine,
            routes,
            launch,
        }
    }

    pub fn host(&self, caller: Caller) -> Host {
        Host::new(
            caller,
            Some(self.dir.path().to_owned()),
            as_engine(&self.engine),
            self.launch.clone(),
        )
    }
}

fn write_token(dir: &Path) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(dir.join("rpc.capture.token"))
        .expect("the capture token");
    file.write_all(TOKEN.as_bytes()).expect("the token");
}

/// Owner-only, so the host writes its log and intake files in it.
#[cfg(unix)]
fn owner_only(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, PermissionsExt::from_mode(0o700)).expect("owner-only");
}

#[cfg(not(unix))]
fn owner_only(_dir: &Path) {}

pub fn chromium() -> Caller {
    Caller {
        browser: "chromium",
        extension_id: CHROMIUM_ID,
    }
}

/// An engine as the host's engine connection.
pub fn as_engine<E: bitwire_nmhost::engine::Engine + 'static>(
    engine: &Arc<E>,
) -> Arc<dyn bitwire_nmhost::engine::Engine> {
    let cloned: Arc<E> = Arc::clone(engine);
    cloned
}

pub fn firefox() -> Caller {
    Caller {
        browser: "firefox",
        extension_id: FIREFOX_ID,
    }
}

pub fn argv(given: Option<&str>) -> Vec<OsString> {
    let mut argv = vec![OsString::from("bitwire-nmhost")];
    if let Some(given) = given {
        argv.push(OsString::from(given));
    }
    argv
}

/// One end of the host's pipes: the test writes requests and reads replies.
pub struct Port {
    input: ReadHalf<DuplexStream>,
    output: WriteHalf<DuplexStream>,
    served: JoinHandle<Exit>,
    next_id: u64,
}

impl Port {
    pub fn start(mut host: Host) -> Self {
        let (reader, writer) = tokio::io::duplex(64 * 1024);
        let (mut host_read, mut host_write) = tokio::io::split(reader);
        let (test_read, test_write) = tokio::io::split(writer);
        let served = tokio::spawn(async move {
            bitwire_nmhost::relay::serve(&mut host_read, &mut host_write, &mut host).await
        });
        Self {
            input: test_read,
            output: test_write,
            served,
            next_id: 0,
        }
    }

    pub async fn ask(&mut self, body: Value) -> Value {
        self.next_id += 1;
        let mut request = body;
        request["id"] = json!(self.next_id);
        self.write(&request).await;
        self.read().await
    }

    pub async fn send_header(&mut self, len: usize) {
        let len = u32::try_from(len).expect("a length");
        self.output.write_all(&len.to_ne_bytes()).await.expect("write");
    }

    pub async fn send_raw(&mut self, body: &[u8]) {
        self.output.write_all(body).await.expect("write");
    }

    async fn write(&mut self, request: &Value) {
        let body = serde_json::to_vec(request).expect("a request");
        let len = u32::try_from(body.len()).expect("a small frame");
        self.output.write_all(&len.to_ne_bytes()).await.expect("write");
        self.output.write_all(&body).await.expect("write");
    }

    async fn read(&mut self) -> Value {
        let mut header = [0; 4];
        self.input.read_exact(&mut header).await.expect("a reply");
        let len = usize::try_from(u32::from_ne_bytes(header)).expect("a reply fits");
        let mut body = vec![0; len];
        self.input.read_exact(&mut body).await.expect("a reply");
        serde_json::from_slice(&body).expect("a reply")
    }

    /// Closes the port and answers with how the run ended. Both halves go:
    /// the host's read sees the port closed only once the whole peer end is
    /// dropped.
    pub async fn close(self) -> Exit {
        let Self {
            input,
            output,
            served,
            ..
        } = self;
        drop(input);
        drop(output);
        served.await.expect("the host runs")
    }
}
