//! `open(route)`: the host files the add's links as an intake document and
//! starts the desktop app with the route, never the URLs in argv. The app,
//! bundled beside the host, or the one already running, takes the route.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use bw_private::CheckedFolder;
use serde_json::json;

use crate::protocol::{HostError, OpenRoute};

/// At most 1,000 URLs and 4 MiB, as the engine's own listing bounds.
const MAX_LINKS: usize = 1_000;
const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;

const INTAKE_FOLDER: &str = "intake";

/// Starts the app; tests record the routes instead.
pub type Launch = Arc<dyn Fn(&str) -> io::Result<()> + Send + Sync>;

pub fn open(
    route: &OpenRoute,
    links: Option<&Vec<String>>,
    data_dir: Option<&Path>,
    launch: &Launch,
) -> Result<String, HostError> {
    let route = match route {
        OpenRoute::Add => {
            let links = links
                .filter(|links| !links.is_empty())
                .ok_or_else(|| HostError::Invalid("an add carries its links".to_owned()))?;
            let intake = write_intake(links, data_dir)?;
            route.with_intake(&intake)
        }
        other => other.with_intake(""),
    };
    launch(&route).map_err(|error| HostError::AppMissing(error.to_string()))?;
    Ok(route)
}

fn write_intake(links: &[String], data_dir: Option<&Path>) -> Result<String, HostError> {
    if links.len() > MAX_LINKS {
        return Err(too_many(links.len()));
    }
    let document = json!(links);
    let text = serde_json::to_string(&document).map_err(|error| HostError::Invalid(error.to_string()))?;
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(too_large(text.len()));
    }
    let id = mint();
    let data_dir = data_dir.ok_or_else(no_folder)?;
    write_file(data_dir, &id, &text).map_err(|error| HostError::Invalid(error.to_string()))?;
    Ok(id)
}

fn too_many(len: usize) -> HostError {
    HostError::Invalid(format!("an add carries at most {MAX_LINKS} links, not {len}"))
}

fn too_large(len: usize) -> HostError {
    HostError::Invalid(format!(
        "an add's links would be {len} bytes, more than the {MAX_DOCUMENT_BYTES} one document holds"
    ))
}

fn no_folder() -> HostError {
    HostError::Invalid("the host has no data folder to file the links in".to_owned())
}

fn mint() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis())
        .unwrap_or_default();
    let random = fastrand::u128(..) & ((1 << 80) - 1);
    ulid::Ulid::from_parts(u64::try_from(millis).unwrap_or(u64::MAX), random).to_string()
}

fn write_file(data_dir: &Path, id: &str, text: &str) -> io::Result<()> {
    let checked = CheckedFolder::open(data_dir)?;
    let intake = checked.folder(INTAKE_FOLDER)?;
    let mut file = intake.create_new(&format!("{id}.json"))?;
    file.write_all(text.as_bytes())?;
    file.flush()
}

/// The app beside the host, as every bundle holds them together.
pub fn start(route: &str) -> io::Result<()> {
    let program = app_program()?;
    let mut command = Command::new(program);
    command
        .arg("--open")
        .arg(route)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    command.process_group(0);
    command.spawn()?;
    Ok(())
}

fn app_program() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let folder = exe
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the host's own folder is unknown"))?;
    Ok(folder.join(format!("bitwire-desktop{}", std::env::consts::EXE_SUFFIX)))
}
