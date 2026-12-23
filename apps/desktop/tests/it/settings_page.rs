//! Which section the settings window opens on.

use bitwire_desktop::settings_window::{page, section};

#[test]
fn a_section_name_of_lowercase_letters_is_kept() {
    assert_eq!(section(Some("appearance")), Some("appearance"));
}

#[test]
fn anything_else_names_no_section() {
    assert_eq!(section(None), None);
    assert_eq!(section(Some("")), None);
    assert_eq!(section(Some("General")), None);
    assert_eq!(section(Some("a/../b")), None);
    assert_eq!(section(Some("a&b=c")), None);
}

#[test]
fn the_page_names_the_section_it_opens_on() {
    assert_eq!(page(Some("advanced")), "index.html?section=advanced");
    assert_eq!(page(None), "index.html");
    assert_eq!(page(Some("x y")), "index.html");
}
