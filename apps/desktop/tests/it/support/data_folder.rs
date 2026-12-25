//! A data folder as the engine's start leaves it: the user's, owner-only,
//! the only kind the shell writes in (#553).

use std::path::Path;

pub fn data_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("data folder");
    #[cfg(unix)]
    std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .expect("owner-only");
    dir
}

/// Makes the data folder `path` as the engine's start does.
pub fn make_data_folder(path: &Path) {
    std::fs::create_dir(path).expect("the engine makes it");
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).expect("owner-only");
}
