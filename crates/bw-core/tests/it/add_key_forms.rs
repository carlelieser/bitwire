//! The forms an add key's fingerprint takes a folder in (ARCHITECTURE
//! §9.2): the system's bytes, tagged by their encoding.

use bw_core::add_key::wide_form;

#[test]
fn a_windows_folder_is_its_code_units_little_endian() {
    let units = [0x0043, 0x003a, 0xd83d, 0xde00, 0xdc00];

    assert_eq!(wide_form(units), "w:43003a003dd800de00dc");
}

#[cfg(unix)]
#[test]
fn a_unix_folder_is_its_bytes() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    let folder = Path::new(OsStr::from_bytes(b"/d/\xff"));

    assert_eq!(bw_core::add_key::folder_form(folder), "u:2f642fff");
}
