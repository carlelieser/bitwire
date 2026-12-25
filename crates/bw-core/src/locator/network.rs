//! Inputs that name a file on another machine, refused before anything
//! opens them: opening one would send the person's sign-in to that
//! machine (#464).

use percent_encoding::percent_decode_str;
use url::Url;

use super::{LocatorError, LocatorErrorKind, without_login};
use crate::ports::{DriveKind, DriveLetter, DrivesPort};

/// Both directions a path's separators may be written in.
const SEPARATORS: [char; 2] = ['\\', '/'];

/// Refuses `input` when it names a file on another machine: a UNC path
/// (`\\server\share`, in either slash), a name in a device namespace
/// other than a local drive's (`\\?\UNC\`, `\\.\UNC\`, `\\?\GLOBALROOT\`),
/// a `file:` URL with a host other than `localhost`, or a path on a
/// drive `drives` does not call local. It fails closed: a drive the
/// system cannot place is refused.
pub fn check_local(input: &str, drives: &dyn DrivesPort) -> Result<(), LocatorError> {
    let text = input.trim();
    let is_network = match file_url(text) {
        Some(url) => is_network_file_url(&url, drives),
        None => is_network_path(text, drives),
    };
    if !is_network {
        return Ok(());
    }
    Err(LocatorError {
        input: without_login(text),
        kind: LocatorErrorKind::NetworkPath,
    })
}

fn file_url(text: &str) -> Option<Url> {
    Url::parse(text).ok().filter(|url| url.scheme() == "file")
}

/// A `file:` URL's path is `/` and then the path it names, so
/// `file:///Z:/` names a drive's.
fn is_network_file_url(url: &Url, drives: &dyn DrivesPort) -> bool {
    if !matches!(url.host_str(), None | Some("" | "localhost")) {
        return true;
    }
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    let named = path.strip_prefix('/').unwrap_or(&path);
    named.starts_with(SEPARATORS) || is_off_machine_drive(named, drives)
}

fn is_network_path(text: &str, drives: &dyn DrivesPort) -> bool {
    let unc = text
        .strip_prefix(SEPARATORS)
        .and_then(|rest| rest.strip_prefix(SEPARATORS));
    match unc {
        Some(rest) => !is_local_device_path(rest, drives),
        None => is_off_machine_drive(text, drives),
    }
}

/// Whether what follows a leading `\\` is `?\X:` or `.\X:` on a local
/// drive. Every other name there, `UNC` and `GLOBALROOT` among them, can
/// reach another machine.
fn is_local_device_path(rest: &str, drives: &dyn DrivesPort) -> bool {
    let drive = rest
        .strip_prefix(['?', '.'])
        .and_then(|named| named.strip_prefix(SEPARATORS))
        .and_then(drive_of);
    drive.is_some_and(|letter| drives.kind(letter) == DriveKind::Local)
}

fn is_off_machine_drive(path: &str, drives: &dyn DrivesPort) -> bool {
    drive_of(path).is_some_and(|letter| drives.kind(letter) != DriveKind::Local)
}

/// The drive a path starts with, as `X:`, or as `X|`, which a `file:`
/// URL may spell it.
fn drive_of(path: &str) -> Option<DriveLetter> {
    let mut characters = path.chars();
    let letter = characters.next()?;
    let colon = characters.next()?;
    matches!(colon, ':' | '|').then_some(())?;
    DriveLetter::new(letter)
}
