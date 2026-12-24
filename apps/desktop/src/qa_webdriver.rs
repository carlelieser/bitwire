//! The WebDriver server QA drives the macOS window through (ADR-0014).
//! Built only with the `qa-webdriver` feature, which no release build
//! turns on, and started only when the app is given
//! `--qa-webdriver-port <port>` (or `--qa-webdriver-port=<port>`). It
//! listens on 127.0.0.1 alone.

use std::ffi::OsString;
use std::fmt;
use std::num::NonZeroU16;

/// The argument that starts the server; the port follows it.
pub const PORT_ARGUMENT: &str = "--qa-webdriver-port";

/// Why the app's arguments start no server, though they ask for one.
#[derive(Debug, PartialEq, Eq)]
pub enum PortArgumentError {
    /// What followed the argument is not a port from 1 to 65535; `None`
    /// when nothing did.
    NotAPort { value: Option<String> },
    /// The argument came more than once, with these values.
    Repeated { values: Vec<Option<String>> },
}

impl fmt::Display for PortArgumentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "can't start the QA WebDriver server: ")?;
        match self {
            Self::NotAPort { value: Some(value) } => {
                write!(
                    formatter,
                    "{PORT_ARGUMENT} needs a port from 1 to 65535, not {value:?}"
                )
            }
            Self::NotAPort { value: None } => {
                write!(formatter, "{PORT_ARGUMENT} needs a port from 1 to 65535 after it")
            }
            Self::Repeated { values } => {
                write!(
                    formatter,
                    "{PORT_ARGUMENT} is given {} times ({values:?}); give it once",
                    values.len()
                )
            }
        }
    }
}

impl std::error::Error for PortArgumentError {}

/// The port the app's arguments ask the server to listen on; `None` when
/// they don't ask for the server.
pub fn requested_port(args: impl IntoIterator<Item = OsString>) -> Result<Option<u16>, PortArgumentError> {
    let mut values = given_values(args);
    if values.len() > 1 {
        return Err(PortArgumentError::Repeated { values });
    }
    let Some(value) = values.pop() else {
        return Ok(None);
    };
    let port = value
        .as_deref()
        .and_then(|value| value.parse::<NonZeroU16>().ok());
    match port {
        Some(port) => Ok(Some(port.get())),
        None => Err(PortArgumentError::NotAPort { value }),
    }
}

/// What follows each `--qa-webdriver-port` in `args`, as the next
/// argument or after `=`; `None` for one at the end.
fn given_values(args: impl IntoIterator<Item = OsString>) -> Vec<Option<String>> {
    let mut args = args.into_iter().map(|arg| arg.to_string_lossy().into_owned());
    let mut values = Vec::new();
    while let Some(arg) = args.next() {
        if arg == PORT_ARGUMENT {
            values.push(args.next());
        } else if let Some(value) = arg
            .strip_prefix(PORT_ARGUMENT)
            .and_then(|rest| rest.strip_prefix('='))
        {
            values.push(Some(value.to_owned()));
        }
    }
    values
}

/// `builder` with the server, when the arguments ask for it.
pub fn with_server<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
    args: impl IntoIterator<Item = OsString>,
) -> Result<tauri::Builder<R>, PortArgumentError> {
    Ok(match requested_port(args)? {
        Some(port) => builder.plugin(tauri_plugin_wdio_webdriver::init_with_port(port)),
        None => builder,
    })
}
