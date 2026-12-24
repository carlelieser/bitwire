//! Downloading a pinned archive from its official upstream, over HTTPS
//! only, with the system's `curl` (on macOS, Windows 10 and later, and
//! every Linux distribution the release builds on).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Source, VendorError};

/// A host, exactly, and the path below it where a project publishes its
/// own releases.
struct Upstream {
    host: &'static str,
    path: &'static str,
}

const UPSTREAMS: &[Upstream] = &[
    Upstream {
        host: "github.com",
        path: "/arvidn/libtorrent/releases/download/",
    },
    Upstream {
        host: "github.com",
        path: "/boostorg/boost/releases/download/",
    },
    Upstream {
        host: "archives.boost.io",
        path: "/release/",
    },
];

/// Release downloads redirect once, to the host that stores the asset.
const MAX_REDIRECTS: &str = "3";

/// Characters a pinned URL never needs: user info, a port, a query or
/// fragment, escapes that could hide a `..`, and curl's globbing.
const REFUSED: &[char] = &['@', ':', '?', '#', '%', '\\', '[', ']', '{', '}'];

/// Downloads `source` into `folder` under its file name.
pub fn download(source: &Source, folder: &Path) -> Result<PathBuf, VendorError> {
    check_upstream(source)?;
    fs::create_dir_all(folder).map_err(|error| VendorError::io("create", folder, &error))?;
    let partial = folder.join(format!("{}.part", source.file_name()));
    let archive = folder.join(source.file_name());
    // `-q` must come first: it keeps curl from reading `~/.curlrc`.
    let status = Command::new("curl")
        .arg("-q")
        .args(["--fail", "--location", "--max-redirs", MAX_REDIRECTS])
        .args(["--silent", "--show-error", "--globoff", "--tlsv1.2"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .arg("--max-filesize")
        .arg(source.bytes.to_string())
        .arg("--output")
        .arg(&partial)
        .arg(&source.url)
        .status()
        .map_err(|error| download_error(source, format!("could not run curl: {error}")))?;
    if !status.success() {
        return Err(download_error(source, format!("curl {status}")));
    }
    fs::rename(&partial, &archive).map_err(|error| VendorError::io("rename", &partial, &error))?;
    Ok(archive)
}

/// Refuses a pin whose URL is not, exactly, below an official upstream's
/// release path.
pub fn check_upstream(source: &Source) -> Result<(), VendorError> {
    if is_upstream(&source.url) {
        return Ok(());
    }
    Err(VendorError::NotUpstream {
        source: source.name.clone(),
        url: source.url.clone(),
    })
}

fn is_upstream(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let is_printable = rest.chars().all(|character| character.is_ascii_graphic());
    if !is_printable || rest.contains(REFUSED) || rest.contains("..") {
        return false;
    }
    let Some((host, path)) = split_host(rest) else {
        return false;
    };
    let has_plain_segments = path
        .split('/')
        .skip(1)
        .all(|segment| !matches!(segment, "" | "."));
    let is_listed = UPSTREAMS
        .iter()
        .any(|upstream| upstream.host == host && path.starts_with(upstream.path));
    has_plain_segments && is_listed
}

/// The host and the path, which keeps its leading `/`.
fn split_host(rest: &str) -> Option<(&str, &str)> {
    let slash = rest.find('/')?;
    Some((&rest[..slash], &rest[slash..]))
}

fn download_error(source: &Source, reason: String) -> VendorError {
    VendorError::Download {
        source: source.name.clone(),
        url: source.url.clone(),
        reason,
    }
}
