//! WebDriver server for driving the macOS window (ADR-0014). Built only with
//! the `qa-webdriver` feature, which no release build turns on, and started
//! only given `--qa-webdriver-port <port>` (or `=<port>`). Listens on
//! 127.0.0.1 alone.

use std::ffi::OsString;
use std::fmt;
use std::num::NonZeroU16;

pub const PORT_ARGUMENT: &str = "--qa-webdriver-port";

#[derive(Debug, PartialEq, Eq)]
pub enum PortArgumentError {
    /// `None` when nothing followed the argument.
    NotAPort {
        value: Option<String>,
    },
    Repeated {
        values: Vec<Option<String>>,
    },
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

pub fn with_server<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
    args: impl IntoIterator<Item = OsString>,
) -> Result<tauri::Builder<R>, PortArgumentError> {
    Ok(match requested_port(args)? {
        Some(port) => builder.plugin(tauri_plugin_wdio_webdriver::init_with_port(port)),
        None => builder,
    })
}
