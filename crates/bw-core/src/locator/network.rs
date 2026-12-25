//! Opening a file on another machine would send the person's sign-in to it.

use percent_encoding::percent_decode_str;
use url::Url;

use super::{LocatorError, LocatorErrorKind, without_login};
use crate::ports::{DriveKind, DriveLetter, DrivesPort};

const SEPARATORS: [char; 2] = ['\\', '/'];

/// Win32 passes a verbatim path on without normalizing it.
const VERBATIM: &str = r"\\?\";

/// Fails closed: a drive the system cannot place is refused.
pub fn check_local(input: &str, drives: &dyn DrivesPort) -> Result<(), LocatorError> {
    let text = input.trim();
    let is_network = match Url::parse(text) {
        Ok(url) if url.scheme() == "file" => is_network_file_url(&url, drives),
        Err(_) if has_file_scheme(text) => true,
        _ => is_network_path(text, drives),
    };
    if !is_network {
        return Ok(());
    }
    Err(LocatorError {
        input: without_login(text),
        kind: LocatorErrorKind::NetworkPath,
    })
}

fn has_file_scheme(text: &str) -> bool {
    text.get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
}

fn is_network_file_url(url: &Url, drives: &dyn DrivesPort) -> bool {
    if !matches!(url.host_str(), None | Some("" | "localhost")) {
        return true;
    }
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    let named = path.strip_prefix('/').unwrap_or(&path);
    named.starts_with(SEPARATORS) || is_off_machine_drive(named, drives)
}

fn is_network_path(text: &str, drives: &dyn DrivesPort) -> bool {
    if is_nt_object_path(text) {
        return true;
    }
    let unc = text
        .strip_prefix(SEPARATORS)
        .and_then(|rest| rest.strip_prefix(SEPARATORS));
    match unc {
        Some(_) => !is_local_verbatim_path(text, drives),
        None => is_off_machine_drive(text, drives),
    }
}

fn is_nt_object_path(text: &str) -> bool {
    text.strip_prefix(SEPARATORS)
        .and_then(|rest| rest.strip_prefix("??"))
        .is_some_and(|rest| rest.starts_with(SEPARATORS))
}

/// Every other name after `\\` can reach another machine.
fn is_local_verbatim_path(text: &str, drives: &dyn DrivesPort) -> bool {
    let Some(named) = text.strip_prefix(VERBATIM) else {
        return false;
    };
    let has_dot_segment = named
        .split(SEPARATORS)
        .any(|segment| matches!(segment, "." | ".."));
    let drive = drive_of(named).filter(|_| named.get(1..3) == Some(r":\"));
    !has_dot_segment && drive.is_some_and(|letter| drives.kind(letter) == DriveKind::Local)
}

fn is_off_machine_drive(path: &str, drives: &dyn DrivesPort) -> bool {
    drive_of(path).is_some_and(|letter| drives.kind(letter) != DriveKind::Local)
}

/// `X|` is how a `file:` URL may spell `X:`.
fn drive_of(path: &str) -> Option<DriveLetter> {
    let mut characters = path.chars();
    let letter = characters.next()?;
    let colon = characters.next()?;
    matches!(colon, ':' | '|').then_some(())?;
    DriveLetter::new(letter)
}
