use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::torrent::{Magnet, MagnetErrorKind};

mod network;

pub use network::check_local;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Locator {
    Url(Url),
    Magnet(MagnetUri),
    File(PathBuf),
}

/// Ordered: a host match beats a scheme match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Handles {
    No,
    Scheme,
    Host,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MagnetUri(String);

impl MagnetUri {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocatorErrorKind {
    NotAnAbsoluteUrl,
    MagnetWithoutInfoHash,
    InvalidMagnet(MagnetErrorKind),
    NotAnAbsolutePath,
    NetworkPath,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatorError {
    /// Without the URL's user name and password, so no error quotes them.
    pub input: String,
    pub kind: LocatorErrorKind,
}

impl fmt::Display for LocatorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            LocatorErrorKind::NotAnAbsoluteUrl => "not an absolute URL",
            LocatorErrorKind::MagnetWithoutInfoHash => "magnet link without an info hash",
            LocatorErrorKind::InvalidMagnet(kind) => kind.reason(),
            LocatorErrorKind::NotAnAbsolutePath => "not an absolute path",
            LocatorErrorKind::NetworkPath => "a file on another machine",
        };
        write!(formatter, "invalid locator {:?}: {reason}", self.input)
    }
}

impl std::error::Error for LocatorError {}

impl fmt::Display for Locator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(url) if has_login(url) => formatter.write_str(without_url_login(url).as_str()),
            Self::Url(url) => formatter.write_str(url.as_str()),
            Self::Magnet(magnet) => formatter.write_str(magnet.as_str()),
            Self::File(path) => write!(formatter, "{}", path.display()),
        }
    }
}

/// `Url`'s own `Debug` prints the login, and a panic message reaches a crash report.
impl fmt::Debug for Locator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(url) => formatter
                .debug_struct("Url")
                .field("link", &without_url_login(url).as_str())
                .field("user", &(!url.username().is_empty()).then_some(Redacted))
                .field("password", &Redacted)
                .finish(),
            Self::Magnet(magnet) => formatter.debug_tuple("Magnet").field(magnet).finish(),
            Self::File(path) => formatter.debug_tuple("File").field(path).finish(),
        }
    }
}

struct Redacted;

impl fmt::Debug for Redacted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

/// Why a link is refused before any protocol is asked (`data.rule` of
/// `unsupported_locator`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum LocatorRule {
    /// Its host is `0.0.0.0` or `::`, which names no host: direct it
    /// reaches this machine, and through a proxy the proxy's (A-141).
    UnspecifiedAddress,
    /// It names a file on another machine, which opening would send the
    /// person's sign-in to (#464).
    NetworkPath,
}

pub fn names_unspecified_address(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(address)) => address.is_unspecified(),
        Some(Host::Ipv6(address)) => IpAddr::V6(address).to_canonical().is_unspecified(),
        _ => false,
    }
}

impl Locator {
    pub fn names_unspecified_address(&self) -> bool {
        matches!(self, Self::Url(url) if names_unspecified_address(url))
    }

    pub fn has_login(&self) -> bool {
        matches!(self, Self::Url(url) if has_login(url))
    }

    #[must_use]
    pub fn without_login(&self) -> Self {
        match self {
            Self::Url(url) => Self::Url(without_url_login(url)),
            other => other.clone(),
        }
    }

    pub fn origin(&self) -> url::Origin {
        match self {
            Self::Url(url) => url.origin(),
            Self::Magnet(_) | Self::File(_) => url::Origin::new_opaque(),
        }
    }

    pub fn parse(input: &str) -> Result<Self, LocatorError> {
        let trimmed = input.trim();
        let error = |kind| LocatorError {
            input: without_login(trimmed),
            kind,
        };
        // `C:\a.torrent` parses as a URL with scheme `c`; it may be typed on Windows
        // and reach an engine anywhere.
        if starts_with_drive_letter(trimmed) {
            return Self::from_path(Path::new(trimmed));
        }
        let url = Url::parse(trimmed).map_err(|_| error(LocatorErrorKind::NotAnAbsoluteUrl))?;
        match url.scheme() {
            "magnet" => parse_magnet(&url).map_err(error),
            // `to_file_path` panics on some hosts on Windows.
            "file" if !matches!(url.host_str(), None | Some("" | "localhost")) => {
                Err(error(LocatorErrorKind::NetworkPath))
            }
            "file" => url
                .to_file_path()
                .map(Self::File)
                .map_err(|()| error(LocatorErrorKind::NotAnAbsolutePath)),
            _ => Ok(Self::Url(url)),
        }
    }

    pub fn from_path(path: &Path) -> Result<Self, LocatorError> {
        if path.is_absolute() || path.to_str().is_some_and(is_drive_absolute) {
            return Ok(Self::File(path.to_owned()));
        }
        Err(LocatorError {
            input: path.display().to_string(),
            kind: LocatorErrorKind::NotAnAbsolutePath,
        })
    }
}

/// `x:foo` is a URL with a one-letter scheme.
fn starts_with_drive_letter(text: &str) -> bool {
    match text.as_bytes() {
        [letter, b':', rest @ ..] if letter.is_ascii_alphabetic() => {
            matches!(rest.first(), None | Some(b'\\' | b'/'))
        }
        _ => false,
    }
}

fn is_drive_absolute(text: &str) -> bool {
    starts_with_drive_letter(text) && text.len() > 2
}

fn has_login(url: &Url) -> bool {
    !url.username().is_empty() || url.password().is_some()
}

fn without_url_login(url: &Url) -> Url {
    let mut bare = url.clone();
    // Only a URL with a host can hold a login, and such a URL can drop it.
    let _ = bare.set_username("");
    let _ = bare.set_password(None);
    bare
}

fn without_login(text: &str) -> String {
    let Some((scheme, rest)) = text.split_once("://") else {
        return text.to_owned();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, after) = rest.split_at(authority_end);
    match authority.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://{host}{after}"),
        None => text.to_owned(),
    }
}

fn parse_magnet(url: &Url) -> Result<Locator, LocatorErrorKind> {
    match Magnet::parse(url.as_str()) {
        Ok(_) => Ok(Locator::Magnet(MagnetUri(url.as_str().to_owned()))),
        Err(MagnetErrorKind::MissingInfoHash) => Err(LocatorErrorKind::MagnetWithoutInfoHash),
        Err(kind) => Err(LocatorErrorKind::InvalidMagnet(kind)),
    }
}
