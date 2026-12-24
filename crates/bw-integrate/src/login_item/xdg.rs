//! Linux: an XDG autostart entry, `<config>/autostart/bitwire.desktop`
//! (the freedesktop.org Desktop Application Autostart Specification).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use super::{App, HIDDEN, LoginItemError, LoginItemPort, LoginItemState, Operation};

/// The entry's file name in the autostart folder; deb and rpm leave it on
/// removal, and a stale entry naming a missing program does nothing.
pub const FILE_NAME: &str = "bitwire.desktop";

const GROUP: &str = "[Desktop Entry]";

/// Keys with which a desktop turns an entry off without removing it.
const TURNED_OFF: &[(&str, &str)] = &[("Hidden", "true"), ("X-GNOME-Autostart-enabled", "false")];

/// The files of the autostart folder.
pub trait AutostartFiles: Send + Sync {
    /// The file's text; `None` when there is no such file.
    fn read(&self, file: &Path) -> io::Result<Option<String>>;
    /// Writes the file whole, making its folder when missing.
    fn write(&self, file: &Path, contents: &str) -> io::Result<()>;
    /// Removes the file; one already gone is no failure.
    fn remove(&self, file: &Path) -> io::Result<()>;
}

/// `$XDG_CONFIG_HOME/autostart`, or `~/.config/autostart` when that is
/// unset, empty, or not absolute; `None` with no home either.
pub fn autostart_folder(config_home: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    let config = config_home
        .map(PathBuf::from)
        .filter(|config| config.has_root())
        .or_else(|| home.map(|home| home.join(".config")))?;
    Some(config.join("autostart"))
}

/// The `Exec` value: the program quoted as one argument, then `--hidden`.
/// The quoting rule escapes `"`, `` ` ``, `$`, and `\`; the string rule then
/// escapes each `\` again; `%` is doubled.
pub fn exec(program: &Path) -> Result<String, LoginItemError> {
    let path = program.to_str().ok_or(LoginItemError::UnwritablePath)?;
    if path.chars().any(char::is_control) {
        return Err(LoginItemError::UnwritablePath);
    }
    let mut quoted = String::from("\"");
    for character in path.chars() {
        match character {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', character]),
            '%' => quoted.push_str("%%"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    Ok(format!("{} {HIDDEN}", quoted.replace('\\', r"\\")))
}

/// The whole entry.
pub fn entry(name: &str, program: &Path) -> Result<String, LoginItemError> {
    Ok(format!(
        "{GROUP}\nType=Application\nName={name}\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exec(program)?
    ))
}

/// Whether a desktop turned the entry off: a key of its main group only.
fn is_turned_off(contents: &str) -> bool {
    contents
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != GROUP)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .any(|(key, value)| TURNED_OFF.contains(&(key.trim(), value.trim())))
}

/// The login item as an autostart entry.
pub struct XdgAutostart<F> {
    files: F,
    file: Option<PathBuf>,
    app: App,
}

impl<F: AutostartFiles> XdgAutostart<F> {
    /// The entry in `folder`, the autostart folder when there is one.
    pub fn new(files: F, folder: Option<PathBuf>, app: App) -> Self {
        Self {
            files,
            file: folder.map(|folder| folder.join(FILE_NAME)),
            app,
        }
    }

    fn file(&self) -> Result<&Path, LoginItemError> {
        self.file.as_deref().ok_or(LoginItemError::Unavailable)
    }

    fn write(&self) -> Result<(), LoginItemError> {
        let program = self.app.program.clone()?;
        let contents = entry(&self.app.name, &program)?;
        self.files
            .write(self.file()?, &contents)
            .map_err(|error| LoginItemError::failed(Operation::Write, &error))
    }

    fn remove(&self) -> Result<(), LoginItemError> {
        self.files
            .remove(self.file()?)
            .map_err(|error| LoginItemError::failed(Operation::Remove, &error))
    }
}

impl<F: AutostartFiles> LoginItemPort for XdgAutostart<F> {
    fn state(&self) -> Result<LoginItemState, LoginItemError> {
        let contents = self
            .files
            .read(self.file()?)
            .map_err(|error| LoginItemError::failed(Operation::Read, &error))?;
        let is_on = contents.is_some_and(|contents| !is_turned_off(&contents));
        Ok(if is_on {
            LoginItemState::On
        } else {
            LoginItemState::Off
        })
    }

    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError> {
        if is_on {
            self.write()?
        } else {
            self.remove()?
        }
        self.state()
    }
}
