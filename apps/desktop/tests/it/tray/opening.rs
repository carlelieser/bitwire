//! The menu the icon is created with, before the engine says anything (#527).

use bitwire_desktop::tray::Tray;
use bitwire_desktop::tray::face::Entry;

use super::support::NOW;

#[test]
fn starts_with_rows_a_tray_host_can_open() {
    let (face, _) = Tray::default().face_at(false, NOW);

    let rows: Vec<_> = face
        .menu
        .iter()
        .filter(|entry| !matches!(entry, Entry::Separator))
        .collect();
    assert!(
        !rows.is_empty(),
        "the first menu holds only separators: {:?}",
        face.menu
    );
    assert_eq!(
        face.menu.first(),
        Some(&Entry::Item {
            text: "Starting engine…".into(),
            action: None
        })
    );
}
