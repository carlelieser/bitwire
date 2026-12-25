//! Linux: an XDG autostart entry, `<config>/autostart/bitwire.desktop`
//! (the freedesktop.org Desktop Application Autostart Specification).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use super::{
    App, HIDDEN, LoginItemError, LoginItemPort, LoginItemState, Operation, Refreshed, refresh_naming,
};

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
/// unset, empty, or not absolute; `None` with no absolute home either.
pub fn autostart_folder(config_home: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    let config = config_home
        .map(PathBuf::from)
        .filter(|config| config.has_root())
        .or_else(|| {
            home.filter(|home| home.has_root())
                .map(|home| home.join(".config"))
        })?;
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

/// The program an `Exec` value starts, when it is quoted as [`exec`] quotes
/// it; `None` for any other form, which nothing here rewrites.
pub fn exec_target(exec: &str) -> Option<PathBuf> {
    let value = unescape_string(exec);
    let mut characters = value.strip_prefix('"')?.chars();
    let mut path = String::new();
    while let Some(character) = characters.next() {
        match character {
            '"' => return Some(PathBuf::from(path)),
            '\\' => path.push(characters.next()?),
            '%' => path.push(characters.next().filter(|next| *next == '%')?),
            other => path.push(other),
        }
    }
    None
}

/// The string rule's escapes: `\s`, `\n`, `\t`, `\r`, and `\\`.
fn unescape_string(value: &str) -> String {
    let mut unescaped = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => unescaped.push(' '),
            Some('n') => unescaped.push('\n'),
            Some('t') => unescaped.push('\t'),
            Some('r') => unescaped.push('\r'),
            Some(other) => unescaped.push(other),
            None => unescaped.push('\\'),
        }
    }
    unescaped
}

/// The whole entry.
pub fn entry(name: &str, program: &Path) -> Result<String, LoginItemError> {
    Ok(format!(
        "{GROUP}\nType=Application\nName={name}\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exec(program)?
    ))
}

/// The keys and values of the entry's main group, in order.
fn main_group(contents: &str) -> impl Iterator<Item = (&str, &str)> {
    contents
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != GROUP)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
}

/// Whether a desktop turned the entry off: a key of its main group only.
fn is_turned_off(contents: &str) -> bool {
    main_group(contents).any(|pair| TURNED_OFF.contains(&pair))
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
            file: folder.map(|folder| folder.join(&app.names.file)),
            files,
            app,
        }
    }

    fn file(&self) -> Result<&Path, LoginItemError> {
        self.file.as_deref().ok_or(LoginItemError::Unavailable)
    }

    fn read(&self) -> Result<Option<String>, LoginItemError> {
        self.files
            .read(self.file()?)
            .map_err(|error| LoginItemError::failed(Operation::Read, &error))
    }

    fn write(&self) -> Result<(), LoginItemError> {
        let program = self.app.program.clone()?;
        let contents = entry(&self.app.names.shown, &program)?;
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
    fn status(&self) -> Result<LoginItemState, LoginItemError> {
        let is_on = self.read()?.is_some_and(|contents| !is_turned_off(&contents));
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
        self.status()
    }

    fn refresh(&self, exists: &dyn Fn(&Path) -> io::Result<bool>) -> Result<Refreshed, LoginItemError> {
        let Some(contents) = self.read()?.filter(|contents| !is_turned_off(contents)) else {
            return Ok(Refreshed::Kept);
        };
        let target = main_group(&contents)
            .find(|(key, _)| *key == "Exec")
            .and_then(|(_, value)| exec_target(value));
        refresh_naming(target, &self.app, exists).apply(|| self.write())
    }

    /// Linux desktops have no one settings page for autostart entries.
    fn open_settings(&self) -> Result<(), LoginItemError> {
        Err(LoginItemError::Unavailable)
    }
}
