//! The WebDriver server QA drives the macOS window through (ADR-0014).
//! Built only with the `qa-webdriver` feature, which no release build
//! turns on, and started only when the app is given
//! `--qa-webdriver-port <port>`. It listens on 127.0.0.1 alone.

use std::ffi::OsString;
use std::fmt;
use std::num::NonZeroU16;

/// The argument that starts the server; the port follows it.
pub const PORT_ARGUMENT: &str = "--qa-webdriver-port";

/// `--qa-webdriver-port` without a port after it, or with something that
/// is not one; `value` is what followed it.
#[derive(Debug, PartialEq, Eq)]
pub struct PortArgumentError {
    pub value: Option<String>,
}

impl fmt::Display for PortArgumentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "can't start the QA WebDriver server: {PORT_ARGUMENT} needs a port from 1 to 65535"
        )?;
        match &self.value {
            Some(value) => write!(formatter, ", not {value:?}"),
            None => write!(formatter, " after it"),
        }
    }
}

impl std::error::Error for PortArgumentError {}

/// The port the app's arguments ask the server to listen on; `None` when
/// they don't ask for the server.
pub fn requested_port(args: impl IntoIterator<Item = OsString>) -> Result<Option<u16>, PortArgumentError> {
    let mut args = args.into_iter();
    if !args.by_ref().any(|arg| arg == PORT_ARGUMENT) {
        return Ok(None);
    }
    let value = args.next().map(|value| value.to_string_lossy().into_owned());
    let port = value
        .as_deref()
        .and_then(|value| value.parse::<NonZeroU16>().ok());
    match port {
        Some(port) => Ok(Some(port.get())),
        None => Err(PortArgumentError { value }),
    }
}

/// `builder` with the server, when the arguments ask for it.
pub fn with_server(
    builder: tauri::Builder<tauri::Wry>,
    args: impl IntoIterator<Item = OsString>,
) -> Result<tauri::Builder<tauri::Wry>, PortArgumentError> {
    Ok(match requested_port(args)? {
        Some(port) => builder.plugin(tauri_plugin_wdio_webdriver::init_with_port(port)),
        None => builder,
    })
}
