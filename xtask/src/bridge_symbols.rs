//! The check that a release build of the torrent adapter holds none of
//! the bridge's test-only accessors (A-79): no Bitwire symbol whose name
//! has `test_` in the bridge's archive or in the adapter's library.

use std::fs;
use std::path::{Path, PathBuf};

/// The test-only accessors' names start so (`src/ffi.rs`).
const MARK: &[u8] = b"test_";
/// What every Bitwire symbol of the bridge names: its C++ namespace, which
/// cxx's shims, Itanium and MSVC mangling all spell out.
const NAMESPACE: &str = "bitwire";
const ARCHIVES: &[&str] = &["libbw_torrent_bridge.a", "bw_torrent_bridge.lib"];
const BUILD_FOLDER: &str = "bw-adapter-torrent-";
const LIBRARY: &str = "libbw_adapter_torrent-";

/// The test-only symbols named in `bytes`, each once, in order: every
/// symbol of Bitwire's whose name holds `test_`.
pub fn test_symbols(bytes: &[u8]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let starts = bytes.windows(MARK.len()).enumerate();
    for (start, _) in starts.filter(|(_, window)| *window == MARK) {
        let symbol = symbol_around(bytes, start);
        let is_new = !found.contains(&symbol);
        if is_new && symbol.contains(NAMESPACE) {
            found.push(symbol);
        }
    }
    found
}

fn is_symbol_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"_$?@.".contains(&byte)
}

/// The run of symbol characters holding `bytes[index]`.
fn symbol_around(bytes: &[u8], index: usize) -> String {
    let start = bytes[..index]
        .iter()
        .rposition(|byte| !is_symbol_byte(*byte))
        .map_or(0, |position| position + 1);
    let end = bytes[index..]
        .iter()
        .position(|byte| !is_symbol_byte(*byte))
        .map_or(bytes.len(), |position| index + position);
    String::from_utf8_lossy(&bytes[start..end]).into_owned()
}

/// Every file of the adapter's build under `profile` (such as
/// `target/release`) that names a test-only symbol, with those symbols.
pub fn check(profile: &Path) -> Result<Vec<(PathBuf, Vec<String>)>, String> {
    let files = built_files(profile)?;
    let mut found = Vec::new();
    for file in files {
        let bytes = fs::read(&file).map_err(|error| format!("read {}: {error}", file.display()))?;
        let symbols = test_symbols(&bytes);
        if !symbols.is_empty() {
            found.push((file, symbols));
        }
    }
    Ok(found)
}

/// The bridge's archives, then the adapter's libraries, under `profile`;
/// an error when no archive is there, as then nothing was checked.
fn built_files(profile: &Path) -> Result<Vec<PathBuf>, String> {
    let archives: Vec<PathBuf> = entries(&profile.join("build"))?
        .into_iter()
        .filter(|folder| has_prefix(folder, BUILD_FOLDER))
        .flat_map(|folder| ARCHIVES.iter().map(move |name| folder.join("out").join(name)))
        .filter(|archive| archive.is_file())
        .collect();
    if archives.is_empty() {
        return Err(format!(
            "no build of the adapter's bridge in {}: build it with `--release -p bw-adapter-torrent --features libtorrent`",
            profile.display()
        ));
    }
    let libraries = entries(&profile.join("deps"))?
        .into_iter()
        .filter(|file| has_prefix(file, LIBRARY) && file.extension().is_some_and(|extension| extension == "rlib"));
    Ok(archives.into_iter().chain(libraries).collect())
}

fn has_prefix(path: &Path, prefix: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(prefix))
}

/// The entries of `folder`, sorted; none when it does not exist.
fn entries(folder: &Path) -> Result<Vec<PathBuf>, String> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let failed = |error: std::io::Error| format!("list {}: {error}", folder.display());
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        paths.push(entry.map_err(failed)?.path());
    }
    paths.sort();
    Ok(paths)
}
