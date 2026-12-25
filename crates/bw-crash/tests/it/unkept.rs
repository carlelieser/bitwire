//! On a volume that keeps no modes the engine refuses the data folder, so a
//! client's hook writes nothing there and a crash's report waits in memory.

use std::fs;
use std::path::Path;

use bw_core::time::Timestamp;
use bw_private::test_support::keep_no_modes_under;

use crate::support::{data_folder, installed, panic_with};

fn on_a_volume_without_modes() -> tempfile::TempDir {
    let data = data_folder();
    keep_no_modes_under(data.path(), 0o755);
    data
}

fn names_in(data: &Path) -> Vec<String> {
    let entries = fs::read_dir(data).expect("the data folder reads");
    entries
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn a_clients_start_makes_nothing_in_a_data_folder_on_a_volume_that_keeps_no_modes() {
    let data = on_a_volume_without_modes();

    let (reports, _switch, _clock) = installed(data.path());
    let held = reports.hold_run(Timestamp(1));

    assert!(held.is_err(), "{held:?}");
    assert_eq!(names_in(data.path()), Vec::<String>::new());
}

#[test]
fn a_crash_on_a_volume_that_keeps_no_modes_writes_nothing_in_the_data_folder() {
    let data = on_a_volume_without_modes();
    let (reports, switch, _clock) = installed(data.path());
    switch.set(true);

    panic_with("on a volume that keeps no modes");

    assert_eq!(names_in(data.path()), Vec::<String>::new());
    assert_eq!(reports.list().expect("list"), []);
}

#[test]
fn a_private_data_folder_gets_its_crashes_folder_as_before() {
    let data = data_folder();
    let (reports, switch, _clock) = installed(data.path());
    switch.set(true);

    panic_with("in a private data folder");

    assert!(data.path().join("crashes").is_dir());
    assert_eq!(reports.list().expect("list").len(), 1);
}
