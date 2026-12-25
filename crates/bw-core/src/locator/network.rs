//! Inputs that name a file on another machine, refused before anything
//! opens them: opening one would send the person's sign-in to that
//! machine (#464).

use percent_encoding::percent_decode_str;
use url::Url;

use super::{LocatorError, LocatorErrorKind, without_login};
use crate::ports::{DriveKind, DriveLetter, DrivesPort};

/// Both directions a path's separators may be written in.
const SEPARATORS: [char; 2] = ['\\', '/'];

/// The one device-namespace prefix taken, on a local drive's root: the
/// verbatim one, which Win32 passes on without normalizing.
const VERBATIM: &str = r"\\?\";

/// Refuses `input` when it names a file on another machine, or could
/// reach one: a UNC path (`\\server\share`, in either slash), a device
/// or NT object name other than `\\?\X:\` on a local drive (`\\.\`,
/// `//?/`, `\??\`, `\\?\UNC\`), a verbatim path with a `.` or `..`
/// segment, a `file:` URL with a host other than `localhost` or one that
/// does not parse, or a path on a drive `drives` does not call local. It
/// fails closed: a drive the system cannot place is refused.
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

/// Whether `text` starts `file:`, as a URL whose host, port or login the
/// parser refused does.
fn has_file_scheme(text: &str) -> bool {
    text.get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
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

/// Whether `text` is in the NT object namespace, `\??\`, which Win32
/// passes on as it is, `\??\UNC\` to a share among it.
fn is_nt_object_path(text: &str) -> bool {
    text.strip_prefix(SEPARATORS)
        .and_then(|rest| rest.strip_prefix("??"))
        .is_some_and(|rest| rest.starts_with(SEPARATORS))
}

/// Whether `text` is `\\?\X:\` on a local drive, with no `.` or `..`
/// segment to climb out of it. Every other name after a leading `\\`,
/// `\\.\`, `UNC` and `GLOBALROOT` among them, can reach another machine.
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

/// The drive a path starts with, as `X:`, or as `X|`, which a `file:`
/// URL may spell it.
fn drive_of(path: &str) -> Option<DriveLetter> {
    let mut characters = path.chars();
    let letter = characters.next()?;
    let colon = characters.next()?;
    matches!(colon, ':' | '|').then_some(())?;
    DriveLetter::new(letter)
}
