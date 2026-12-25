//! The endpoint is named by a hash of the data folder's path, so of the
//! home folder's (A-141): no log form names the hash, and stderr names the
//! endpoint in full.

use std::path::Path;
use std::sync::Arc;

use bw_core::location::{Surroundings, locate};
use bw_core::own_path::{Home, OwnLine};
use bw_core::paths::Endpoint;
use bw_engine::{Engine, EngineConfig, Listening, NoPolicy, StartError};

use super::assert_private;

/// The hash an endpoint is named by: a pipe's `bitwire-<hash>`, or a
/// runtime socket's `rpc-<hash>.sock`.
fn hash_of(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Pipe(name) => name.rsplit('-').next().expect("a hashed name").to_owned(),
        Endpoint::Socket(path) => {
            let name = path.file_stem().expect("a name").to_string_lossy();
            name.strip_prefix("rpc-").expect("a hashed name").to_owned()
        }
    }
}

/// An engine whose data folder is `data` and whose home is `home`, the
/// temporary folder itself, as a socket's path is short.
fn config_in(home: &Path, data: &Path, surroundings: &Surroundings) -> EngineConfig {
    let location = locate(surroundings, Some(data)).expect("a location");
    let mut config =
        EngineConfig::for_home(location, Home::new(Some(home.to_path_buf()))).with_policy(Arc::new(NoPolicy));
    config.download_dir = home.join("downloads");
    config
}

/// The lines an engine at `config` logs where it listens.
fn listening_lines(config: &EngineConfig) -> Vec<String> {
    vec![
        Listening::of(config).to_string(),
        format!("{config:?}"),
        format!("{:?}", config.roots()),
    ]
}

/// `refused` could not listen on the endpoint named by `hash`: stderr
/// names it in full, and neither its log forms nor `lines` do. Gives
/// `lines` with those log forms, for the check against the home folder.
fn assert_unhashed(mut lines: Vec<String>, refused: &StartError, hash: &str) -> Vec<String> {
    assert!(matches!(refused, StartError::Io { .. }), "{refused:?}");
    let shown = refused.terminal().to_string();
    assert!(shown.contains(hash), "stderr names the endpoint in full: {shown}");
    lines.extend([refused.to_string(), format!("{refused:?}")]);
    for line in &lines {
        assert!(!line.contains(hash), "a line names the endpoint's hash: {line}");
    }
    lines
}

/// A runtime socket is named by a hash of the data folder's path, so of
/// the home folder's (A-141). The engine listens on one, then cannot make
/// its folder: no log line names the hash, and stderr names it in full.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn no_log_line_names_the_endpoint_by_its_hash_of_the_home_folder() {
    let root = tempfile::tempdir().expect("a folder");
    let home = root.path().to_path_buf();
    let (data, run) = (home.join("data"), home.join("run"));
    let endpoint = bw_core::paths::runtime_socket(&data, &run);
    let hash = hash_of(&endpoint);
    let surroundings = Surroundings {
        listening: Some(endpoint),
        ..Surroundings::default()
    };
    let config = config_in(&home, &data, &surroundings);
    let engine = Engine::start(config.clone())
        .await
        .expect("an engine on its runtime socket");
    let lines = listening_lines(&config);
    engine.shutdown().await;
    std::fs::remove_dir_all(run.join("bitwire")).expect("the socket's folder");
    std::fs::write(run.join("bitwire"), "").expect("a file where the socket's folder goes");

    let refused = Engine::start(config)
        .await
        .err()
        .expect("no folder for the socket");

    assert_private(&assert_unhashed(lines, &refused, &hash), &home);
}

/// A pipe is named by a hash of the data folder's path, so of the home
/// folder's (A-141). One engine holds its pipe; a second, at another data
/// folder, is told to listen on it and cannot: no log line names the
/// hash, and stderr names it in full. Never run yet: no Windows guest
/// runs the tests (#285).
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn no_log_line_names_the_pipe_by_its_hash_of_the_home_folder() {
    let root = tempfile::tempdir().expect("a folder");
    let home = root.path().to_path_buf();
    let holder = config_in(&home, &home.join("data"), &Surroundings::default());
    let endpoint = holder.endpoint().clone();
    assert!(matches!(endpoint, Endpoint::Pipe(_)), "{endpoint:?}");
    let hash = hash_of(&endpoint);
    let held = Engine::start(holder.clone())
        .await
        .expect("an engine on its pipe");
    let surroundings = Surroundings {
        listening: Some(endpoint),
        ..Surroundings::default()
    };
    let second = config_in(&home, &home.join("other"), &surroundings);
    let lines = [listening_lines(&holder), listening_lines(&second)].concat();

    let refused = Engine::start(second).await.err().expect("the pipe is held");

    held.shutdown().await;
    assert_private(&assert_unhashed(lines, &refused, &hash), &home);
}
