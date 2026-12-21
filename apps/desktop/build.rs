use std::env;
use std::path::{Path, PathBuf};

fn main() {
    if let Some(dir) = profile_dir() {
        println!("cargo:rustc-env=BITWIRE_PROFILE_DIR={}", dir.display());
    }
    tauri_build::build();
}

/// The folder this profile builds into, where a debug build finds the
/// engine: `OUT_DIR` is `<profile>/build/<package>-<hash>/out`.
fn profile_dir() -> Option<PathBuf> {
    let out = PathBuf::from(env::var_os("OUT_DIR")?);
    out.ancestors().nth(3).map(Path::to_path_buf)
}
