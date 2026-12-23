//! The `config.toml` a split install leaves in the data folder.

use std::path::Path;

use bitwire_desktop::left_over::{self, LeftOver};
use bitwire_desktop::link::Folders;

fn split(dir: &Path) -> Folders {
    Folders {
        data: dir.join("data"),
        config: dir.join("config"),
    }
}

fn write_config(folder: &Path) {
    std::fs::create_dir_all(folder).expect("folder");
    std::fs::write(folder.join("config.toml"), "").expect("write config.toml");
}

#[test]
fn a_file_in_the_data_folder_is_left_over_when_the_engine_reads_another_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folders = split(dir.path());
    write_config(&folders.data);

    let found = left_over::find(&folders);

    let expected = LeftOver {
        found: folders.data.join("config.toml"),
        read_from: folders.config.join("config.toml"),
    };
    assert_eq!(found, Some(expected));
}

#[test]
fn a_file_the_engine_reads_is_not_left_over() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folders = split(dir.path());
    write_config(&folders.config);

    assert_eq!(left_over::find(&folders), None);
}

#[test]
fn one_folder_for_both_leaves_nothing_over() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folders = Folders::in_data(dir.path().join("data"));
    write_config(&folders.data);

    assert_eq!(left_over::find(&folders), None);
}

#[test]
fn without_a_file_there_is_nothing_over() {
    let dir = tempfile::tempdir().expect("temp dir");

    assert_eq!(left_over::find(&split(dir.path())), None);
}
