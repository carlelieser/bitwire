use bw_app::AppError;
use bw_core::bounded::Label;
use serde_json::json;

use super::app_error;

#[test]
fn a_full_data_folder_is_refused_as_no_space_with_its_volume() {
    let full = AppError::DataFolderFull {
        volume: Some(Label::cut("Macintosh HD")),
    };

    let refused = app_error(full);

    assert_eq!(
        refused.data,
        json!({ "kind": "storage", "storage": "no_space", "volume": "Macintosh HD" })
    );
    assert_eq!(
        refused.message,
        "Macintosh HD, where Bitwire keeps its data, is full"
    );
}

#[test]
fn a_full_data_folder_whose_volume_is_unknown_names_none() {
    let refused = app_error(AppError::DataFolderFull { volume: None });

    assert_eq!(refused.data, json!({ "kind": "storage", "storage": "no_space" }));
    assert_eq!(refused.message, "the disk where Bitwire keeps its data is full");
}
