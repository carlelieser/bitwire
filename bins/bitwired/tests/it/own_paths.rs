//! What `bitwired` says on stderr, its log, names its own folders with the
//! home folder written as `~`, so the account name never appears
//! (FEATURES F-7.3). The home folder is a temporary one, given as `HOME`.

#![cfg(unix)]

use std::io::Read;
use std::path::Path;
use std::process::Command;

use crate::support::{self, Daemon, command, exit};
use bw_engine::EngineConfig;

/// A config in `home`, and the command that runs it with `home` as `HOME`.
fn in_home(home: &Path) -> (EngineConfig, Command) {
    let mut config = support::config_in(home);
    config.config_dir = home.join("config");
    let mut command = command(&config);
    command.env("HOME", home);
    (config, command)
}

fn assert_home_unnamed(said: &str, home: &Path) {
    let home = home.display().to_string();
    assert!(!said.contains(&home), "stderr names the home folder: {said}");
}

#[test]
fn the_startup_lines_write_the_home_folder_as_a_tilde() {
    let home = tempfile::tempdir().expect("temp dir");
    let (config, mut command) = in_home(home.path());
    std::fs::create_dir_all(&config.data_dir).expect("data folder");
    std::fs::write(config.data_dir.join("config.toml"), "").expect("old config.toml");

    let mut daemon = Daemon::start(&mut command);
    daemon.child.kill().expect("kill bitwired");
    daemon.child.wait().expect("wait for bitwired");
    let mut said = std::mem::take(&mut daemon.said);
    let mut stderr = daemon.child.stderr.take().expect("stderr");
    stderr.read_to_string(&mut said).expect("read stderr");

    assert!(
        said.contains("notice: ~/data/config.toml is not read; settings come from ~/config/config.toml"),
        "{said}"
    );
    assert!(said.contains("listening on ~/"), "{said}");
    assert_home_unnamed(&said, home.path());
}

#[test]
fn a_refused_start_writes_the_home_folder_as_a_tilde() {
    let home = tempfile::tempdir().expect("temp dir");
    let (_, mut first) = in_home(home.path());
    let _daemon = Daemon::start(&mut first);
    let (_, mut second) = in_home(home.path());

    let mut child = second.spawn().expect("spawn bitwired");
    let (status, said) = exit(&mut child);

    assert_eq!(status, Some(3));
    assert!(said.contains("already running with ~/data"), "{said}");
    assert_home_unnamed(&said, home.path());
}
