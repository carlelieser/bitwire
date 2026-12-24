//! Fail closed: a thing whose protection cannot be had is not made at all.

use super::*;

/// A system that cannot build the protection, but would make the thing
/// with the access it inherits if asked.
struct Unprotectable;

impl Maker for Unprotectable {
    type Protection = ();

    fn protection(&self, object: Object) -> io::Result<()> {
        Err(io::Error::other(format!("no access list for a {object:?}")))
    }

    fn make_dir(&self, path: &Path, _: &()) -> io::Result<()> {
        std::fs::create_dir(path)
    }

    fn make_file(&self, path: &Path, _: &()) -> io::Result<File> {
        File::create_new(path)
    }
}

#[test]
fn a_folder_whose_protection_fails_is_not_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let made = create_dir_with(&Unprotectable, &path);

    assert!(made.is_err(), "made without its protection");
    assert!(!path.exists(), "a folder was made with inherited access");
}

#[test]
fn a_file_whose_protection_fails_is_not_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");

    let made = create_file_with(&Unprotectable, &path);

    assert!(made.is_err(), "made without its protection");
    assert!(!path.exists(), "a file was made with inherited access");
}
