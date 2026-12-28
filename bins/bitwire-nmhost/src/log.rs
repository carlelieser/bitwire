//! The host's log: `<data_dir>/logs/nmhost.log`, written through the data
//! folder's own check, and its privacy rules: a line names a job's id and a
//! host only, never a path, a secret, or a whole link. A line that cannot be
//! written is left.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use bw_private::CheckedFolder;

const FOLDER: &str = "logs";
const FILE: &str = "nmhost.log";

pub struct Log {
    file: Option<File>,
}

pub fn open(data_dir: Option<&Path>) -> Log {
    let file = data_dir
        .and_then(|dir| CheckedFolder::open(dir).ok())
        .and_then(|checked| checked.folder(FOLDER).ok())
        .and_then(|logs| logs.open_or_create(FILE).ok());
    Log { file }
}

impl Log {
    /// Seeks to the end first: another browser's host may write to the same
    /// file.
    pub fn note(&mut self, line: &str) {
        let Some(file) = &mut self.file else {
            return;
        };
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or_default();
        let _ = file.seek(SeekFrom::End(0));
        let _ = writeln!(file, "{seconds} {line}");
        let _ = file.flush();
    }
}
