//! The settings file, `config.toml`, and Bitwire's own folder for it
//! (A-167), on every system through the fake.

use super::*;
use crate::config::{ConfigFolder, ConfigPart, ConfigState, ensure_config_with};

fn config_file() -> (tempfile::TempDir, std::path::PathBuf) {
    let (dir, folder) = existing();
    let file = folder.join("config.toml");
    std::fs::write(&file, "").expect("a settings file");
    (dir, file)
}

#[test]
fn a_settings_file_others_may_read_that_cannot_be_made_private_is_read_with_a_warning() {
    let (_dir, file) = config_file();
    let fake = Fake {
        repair_fails: true,
        ..Fake::with(0o644)
    };

    let state = ensure_config_with(&fake, &file, ConfigFolder::Shared);

    assert_eq!(state, Ok(ConfigState::NotPrivate));
}

#[test]
fn a_settings_file_others_may_change_refuses_by_the_part_they_may() {
    let (_dir, file) = config_file();

    let shared = ensure_config_with(&Fake::with(0o666), &file, ConfigFolder::Shared);
    let own = ensure_config_with(&Fake::with(0o777), &file, ConfigFolder::Own);

    assert_eq!(shared, Err(ConfigPart::File));
    assert_eq!(own, Err(ConfigPart::Folder));
}

#[test]
fn no_settings_file_is_neither_read_nor_checked() {
    let (_dir, folder) = existing();
    let fake = Fake::with(0o777);

    let state = ensure_config_with(&fake, &folder.join("config.toml"), ConfigFolder::Own);

    assert_eq!(state, Ok(ConfigState::Absent));
    assert_eq!(fake.reads.get(), 0);
}
