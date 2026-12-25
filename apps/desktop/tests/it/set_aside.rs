//! Setting `config.toml` aside, on every platform; in a data folder that is
//! also the config folder, only through the folder the shell checked
//! (A-160 Q3, C1).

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

/// The config folder is the data folder, as on macOS.
fn set_aside_in(dir: &Path) -> Result<settings_file::SetAside, String> {
    settings_file::set_aside(dir, dir, "2026-12-21")
}

#[test]
fn a_file_set_aside_before_is_never_replaced() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("config.toml.broken-2026-12-21"), "first").expect("write");
    write_config(dir.path(), "second");

    let aside = set_aside_in(dir.path()).expect("set aside");

    assert_eq!(aside.saved_name(), "config.toml.broken-2026-12-21-2");
    let first = std::fs::read_to_string(dir.path().join("config.toml.broken-2026-12-21"));
    assert_eq!(first.expect("first file"), "first");
}

#[test]
fn a_file_put_back_has_its_name_and_its_text() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = write_config(dir.path(), BAD_FILE);

    set_aside_in(dir.path())
        .expect("set aside")
        .put_back()
        .expect("put back");

    assert_eq!(std::fs::read_to_string(path).expect("config.toml"), BAD_FILE);
}

#[test]
fn a_config_folder_of_its_own_is_set_aside_in_by_its_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = dir.path().join("config");
    write_config(&config, BAD_FILE);

    let aside = settings_file::set_aside(&config, &dir.path().join("data"), "2026-12-21");

    assert!(aside.is_ok(), "{aside:?}");
    assert!(config.join("config.toml.broken-2026-12-21").is_file());
}

#[test]
fn without_a_file_there_is_nothing_to_set_aside() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = set_aside_in(dir.path()).expect_err("no file");

    assert!(error.contains("config.toml"), "{error}");
}

/// The data folder is checked before anything in it is renamed; one that
/// fails keeps its `config.toml` (C1).
#[cfg(unix)]
#[test]
fn nothing_is_renamed_in_a_data_folder_that_fails_the_check() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("temp dir");
    let path = write_config(dir.path(), BAD_FILE);
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o777)).expect("open it");

    let aside = set_aside_in(dir.path());

    assert!(aside.is_err(), "{aside:?}");
    assert_eq!(std::fs::read_to_string(path).expect("config.toml"), BAD_FILE);
}
