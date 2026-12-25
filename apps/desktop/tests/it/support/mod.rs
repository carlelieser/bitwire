//! A server of update feeds and packages, signed with a key made for the
//! test and forgotten after it.

mod data_folder;

pub use data_folder::{data_folder, make_data_folder};

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use minisign::{KeyAlgorithm, KeyPair};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

/// A release in a channel's feed. `signed_as` is the version its signature
/// names, or `None` for a signature by someone else's key.
pub struct Release<'a> {
    pub version: &'a str,
    pub signed_as: Option<&'a str>,
    pub package: &'a [u8],
}

pub struct UpdateServer {
    address: String,
    key: KeyPair,
    files: Files,
    /// Each request's head.
    requests: Arc<Mutex<Vec<String>>>,
    /// Whether packages go without a stated size.
    hides_size: Arc<AtomicBool>,
}

impl UpdateServer {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let (files, requests) = (Files::default(), Arc::<Mutex<Vec<String>>>::default());
        let hides_size = Arc::<AtomicBool>::default();
        let (served, seen, hidden) = (Arc::clone(&files), Arc::clone(&requests), Arc::clone(&hides_size));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                answer(stream, &served, &seen, hidden.load(Ordering::Relaxed)).await;
            }
        });
        Self {
            address,
            key: KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).expect("key"),
            files,
            requests,
            hides_size,
        }
    }

    /// Serves packages without saying how big they are.
    pub fn hide_size(&self) {
        self.hides_size.store(true, Ordering::Relaxed);
    }

    pub fn publish(&self, channel: &str, release: &Release) {
        let stranger = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).expect("key");
        let key = release.signed_as.map_or(&stranger, |_| &self.key);
        let version = release.signed_as.unwrap_or(release.version);
        let comment = format!("timestamp:1\tfile:package\tversion:{version}");
        let signature = minisign::sign(None, &key.sk, Cursor::new(release.package), Some(&comment), None);
        let signature = signature.expect("sign").into_string();
        let target = tauri_plugin_updater::target().expect("a supported system");
        let path = format!("/{channel}-{}", release.version);
        let feed = json!({
            "version": release.version,
            "platforms": { target: {
                "url": format!("{}{path}", self.address),
                "signature": STANDARD.encode(signature),
            } }
        });
        let mut files = self.files.lock().expect("files");
        files.insert(path, release.package.to_vec());
        files.insert(format!("/{channel}.json"), feed.to_string().into_bytes());
    }

    /// The updater settings of an app that trusts this server's key.
    pub fn config(&self) -> serde_json::Value {
        let key = self.key.pk.to_box().expect("public key").to_string();
        json!({
            "endpoints": [format!("{}/{{{{channel}}}}.json", self.address)],
            "pubkey": STANDARD.encode(key),
            "requireSignedVersion": true,
        })
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("requests").clone()
    }
}

/// How much of a package goes out at once. After each piece the server
/// yields, which puts it behind the client that the piece woke, so the
/// client reads every piece as a separate chunk.
const PIECE: usize = 4_096;

async fn answer(mut stream: TcpStream, files: &Files, requests: &Mutex<Vec<String>>, hides_size: bool) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.expect("a request"));
    }
    let head = String::from_utf8(head).expect("text");
    let path = head.split(' ').nth(1).expect("a path").to_owned();
    requests.lock().expect("requests").push(head);
    let body = files.lock().expect("files").get(&path).cloned();
    let status = if body.is_some() { "200 OK" } else { "404 Not Found" };
    let body = body.unwrap_or_default();
    let is_package = !path.ends_with(".json");
    let length = if hides_size && is_package {
        String::new()
    } else {
        format!("content-length: {}\r\n", body.len())
    };
    let head = format!("HTTP/1.1 {status}\r\n{length}connection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await.expect("head");
    for piece in body.chunks(PIECE) {
        stream.write_all(piece).await.expect("body");
        stream.flush().await.expect("flush");
        tokio::task::yield_now().await;
    }
}
