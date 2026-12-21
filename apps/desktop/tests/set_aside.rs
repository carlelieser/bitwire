//! Setting `config.toml` aside, on every platform.

use std::path::{Path, PathBuf};

use bitwire_desktop::settings_file;
use bw_core::paths;

const BAD_FILE: &str = "[connections]\nper_jobs = 2\n";

fn write_config(config_dir: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(config_dir).expect("config dir");
    let path = paths::config_file(config_dir);
    std::fs::write(&path, text).expect("write config.toml");
    path
}

#[test]
fn a_file_set_aside_before_is_never_replaced() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("config.toml.broken-2026-12-21"), "first").expect("write");
    write_config(dir.path(), "second");

    let aside = settings_file::set_aside(dir.path(), "2026-12-21").expect("set aside");

    assert_eq!(aside.saved_name(), "config.toml.broken-2026-12-21-2");
    let first = std::fs::read_to_string(dir.path().join("config.toml.broken-2026-12-21"));
    assert_eq!(first.expect("first file"), "first");
}

#[test]
fn a_file_put_back_has_its_name_and_its_text() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = write_config(dir.path(), BAD_FILE);

    settings_file::set_aside(dir.path(), "2026-12-21")
        .expect("set aside")
        .put_back()
        .expect("put back");

    assert_eq!(std::fs::read_to_string(path).expect("config.toml"), BAD_FILE);
}

#[test]
fn without_a_file_there_is_nothing_to_set_aside() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = settings_file::set_aside(dir.path(), "2026-12-21").expect_err("no file");

    assert!(error.contains("config.toml"), "{error}");
}
