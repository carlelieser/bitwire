use crate::support::records::record;
use bw_core::api::job::JobView;
use bw_core::bounded::Label;
use bw_core::job::{PauseReason, State};
use bw_core::ports::{DiskFull, JobErrors, JobRecord};
use serde_json::{Value, json};

fn full(disk_full: DiskFull) -> Value {
    let paused = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };
    let job = JobRecord {
        errors: JobErrors {
            disk_full: Some(disk_full),
            ..record(paused).errors
        },
        ..record(paused)
    };
    let wire = serde_json::to_value(JobView::new(&job, |_| true)).expect("serializes");
    wire["diskFull"].clone()
}

#[test]
fn a_full_data_folder_names_its_volume_without_the_room_it_needs() {
    let wire = full(DiskFull::data_folder(Some(Label::cut("Macintosh HD"))));

    assert_eq!(wire, json!({ "volume": "Macintosh HD", "dataFolder": true }));
}

#[test]
fn a_full_data_folder_whose_volume_is_unknown_says_only_so() {
    let wire = full(DiskFull::data_folder(None));

    assert_eq!(wire, json!({ "dataFolder": true }));
}

#[test]
fn a_full_download_disk_sends_no_data_folder() {
    let wire = full(DiskFull::on(Label::cut("Backup"), Some(6)));

    assert!(wire.get("dataFolder").is_none(), "{wire}");
}

#[test]
fn a_data_folder_pause_never_needs_bytes() {
    let paused = DiskFull::data_folder(Some(Label::cut("Macintosh HD")));

    assert_eq!(paused.needed_bytes, None);
}
