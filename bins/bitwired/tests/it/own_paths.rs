//! How `bitwired` names its own folders on stderr: in full, as stderr is
//! the person's own terminal (A-123), but for a data folder it refused or
//! found held, which it names by its role when stderr is no terminal
//! (A-140), as here. The log's copy, with the home folder
//! as `~`, is tested in bw-engine's `start_lines`. The home folder is a
//! temporary one, given as `HOME`.

#![cfg(unix)]

use std::io::Read;
use std::path::Path;
use std::process::Command;

use crate::support::{self, Daemon, command, exit};
use bw_engine::EngineConfig;

/// A config in `home`, and the command that runs it with `home` as `HOME`.
fn in_home(home: &Path) -> (EngineConfig, Command) {
    let config = support::config_apart(home);
    let mut command = command(&config);
    // The socket is then in the data folder on every Unix.
    command.env("HOME", home).env_remove("XDG_RUNTIME_DIR");
    (config, command)
}

#[test]
fn the_startup_lines_write_each_own_folder_in_full() {
    let home = tempfile::tempdir().expect("temp dir");
    let (config, mut command) = in_home(home.path());
    std::fs::create_dir_all(config.data_dir()).expect("data folder");
    std::fs::write(config.data_dir().join("config.toml"), "").expect("old config.toml");

    let mut daemon = Daemon::start(&mut command);
    daemon.child.kill().expect("kill bitwired");
    daemon.child.wait().expect("wait for bitwired");
    let mut said = std::mem::take(&mut daemon.said);
    let mut stderr = daemon.child.stderr.take().expect("stderr");
    stderr.read_to_string(&mut said).expect("read stderr");

    let old = config.data_dir().join("config.toml");
    let current = config.config_dir().join("config.toml");
    let notice = format!(
        "notice: {} is not read; settings come from {}",
        old.display(),
        current.display()
    );
    assert!(said.contains(&notice), "{said}");
    let listening = format!("listening on {}", config.data_dir().display());
    assert!(said.contains(&listening), "{said}");
    assert!(!said.contains("~"), "{said}");
}

#[test]
fn a_held_data_folder_is_named_by_its_role_on_a_stderr_that_is_no_terminal() {
    let home = tempfile::tempdir().expect("temp dir");
    let (config, mut first) = in_home(home.path());
    let _daemon = Daemon::start(&mut first);
    let (_, mut second) = in_home(home.path());

    let mut child = second.spawn().expect("spawn bitwired");
    let (status, said) = exit(&mut child);

    assert_eq!(status, Some(3));
    let by_role = "already running with the data folder";
    let (refused, besides) = said.split_once('\n').expect("the refusal and the line after it");
    assert!(refused.contains(by_role), "{said}");
    assert!(besides.contains(by_role), "{said}");
    assert!(!said.contains(&config.data_dir().display().to_string()), "{said}");
}
