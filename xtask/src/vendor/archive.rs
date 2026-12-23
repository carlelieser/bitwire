//! Checking an archive against its pin, then unpacking the parts of it
//! that are pinned, as plain files and folders only. The archive is read
//! once, into a private copy whose bytes are hashed as they are written;
//! only a `Verified` reads that copy, so what is unpacked is what was hashed
//! whatever happens to the archive's own file meanwhile.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Seek as _, Write as _};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest as _, Sha256};
use tar::EntryType;

use super::{Mismatch, Source, VendorError};

/// An archive whose bytes are the pinned ones, held open as a private copy.
pub struct Verified {
    copy: Option<File>,
    path: PathBuf,
}

/// Copies `archive` to `private`, checking its size and SHA-256 against
/// its pin on the bytes copied.
pub fn verify(source: &Source, archive: &Path, private: &Path) -> Result<Verified, VendorError> {
    let file = File::open(archive).map_err(|error| VendorError::io("open", archive, &error))?;
    let size = file
        .metadata()
        .map_err(|error| VendorError::io("read", archive, &error))?
        .len();
    check_size(source, size)?;
    remove_file(private)?;
    // Owned from here, so any failure below removes the partial copy.
    let mut verified = Verified {
        copy: Some(create_private(private)?),
        path: private.to_path_buf(),
    };
    let copy = verified.copy.as_mut().expect("the copy was just created");
    let (copied, actual) = copy_hashing(file.take(source.bytes + 1), copy)
        .map_err(|error| VendorError::io("copy", archive, &error))?;
    check_size(source, copied)?;
    if actual != source.sha256 {
        return Err(VendorError::Checksum(Mismatch {
            source: source.name.clone(),
            expected: source.sha256.clone(),
            actual,
        }));
    }
    Ok(verified)
}

impl Verified {
    /// Unpacks the kept parts into `staging`, from the bytes that were
    /// hashed, then removes the private copy.
    pub fn unpack(mut self, source: &Source, staging: &Path) -> Result<(), VendorError> {
        let mut copy = self.copy.take().expect("a verified archive is unpacked once");
        copy.rewind()
            .map_err(|error| VendorError::io("read", &self.path, &error))?;
        let unpacked = unpack_entries(source, BufReader::new(&copy), staging);
        drop(copy);
        unpacked.map_err(|error| error.located(&self.path))?;
        remove_file(&self.path)
    }
}

impl Drop for Verified {
    fn drop(&mut self) {
        // Closed first, so Windows can remove it. A copy left behind is
        // ours alone and is removed before the next run writes it.
        drop(self.copy.take());
        let _ = fs::remove_file(&self.path);
    }
}

fn check_size(source: &Source, actual: u64) -> Result<(), VendorError> {
    if actual == source.bytes {
        return Ok(());
    }
    Err(VendorError::Size(Mismatch {
        source: source.name.clone(),
        expected: source.bytes,
        actual,
    }))
}

fn create_private(path: &Path) -> Result<File, VendorError> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .map_err(|error| VendorError::io("create", path, &error))
}

fn copy_hashing(mut from: impl Read, to: &mut File) -> io::Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut total = 0;
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        to.write_all(&buffer[..read])?;
        total += read as u64;
    }
    to.flush()?;
    let sum = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((total, sum))
}

pub(super) fn remove_file(path: &Path) -> Result<(), VendorError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(VendorError::io("remove", path, &error)),
        _ => Ok(()),
    }
}

/// An unpacking failure, before it knows which file it read.
enum Unpack {
    Read(io::Error),
    Other(VendorError),
}

impl Unpack {
    fn located(self, archive: &Path) -> VendorError {
        match self {
            Self::Read(error) => VendorError::io("unpack", archive, &error),
            Self::Other(error) => error,
        }
    }
}

fn unpack_entries(source: &Source, reader: impl Read, staging: &Path) -> Result<(), Unpack> {
    let mut entries = tar::Archive::new(GzDecoder::new(reader));
    for entry in entries.entries().map_err(Unpack::Read)? {
        let mut entry = entry.map_err(Unpack::Read)?;
        let kind = entry.header().entry_type();
        if kind == EntryType::XGlobalHeader {
            continue;
        }
        let path = entry.path().map_err(Unpack::Read)?.into_owned();
        let Some(relative) = kept(source, &path).map_err(Unpack::Other)? else {
            continue;
        };
        let destination = staging.join(relative);
        let written = match kind {
            EntryType::Directory => fs::create_dir_all(&destination)
                .map_err(|error| VendorError::io("create", &destination, &error)),
            EntryType::Regular | EntryType::Continuous => write_file(&mut entry, &destination),
            _ => Err(refused(source, &path, "only files and folders are unpacked")),
        };
        written.map_err(Unpack::Other)?;
    }
    Ok(())
}

/// Where below the source's folder an entry goes, or `None` when it is not
/// kept. An entry that would land outside the archive's folder is refused
/// wherever it is.
fn kept(source: &Source, path: &Path) -> Result<Option<PathBuf>, VendorError> {
    let is_plain = path
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if !is_plain {
        return Err(refused(source, path, "the path leaves the archive's folder"));
    }
    let Ok(relative) = path.strip_prefix(&source.root) else {
        return Err(refused(source, path, "the entry is outside the archive's folder"));
    };
    let is_kept = source.keep.iter().any(|keep| relative.starts_with(keep));
    Ok(is_kept.then(|| relative.to_path_buf()))
}

fn write_file(entry: &mut impl Read, destination: &Path) -> Result<(), VendorError> {
    let folder = destination.parent().expect("an entry below the staging folder");
    fs::create_dir_all(folder).map_err(|error| VendorError::io("create", folder, &error))?;
    let mut file =
        File::create_new(destination).map_err(|error| VendorError::io("create", destination, &error))?;
    io::copy(entry, &mut file).map_err(|error| VendorError::io("write", destination, &error))?;
    Ok(())
}

fn refused(source: &Source, path: &Path, reason: &'static str) -> VendorError {
    VendorError::Refused {
        source: source.name.clone(),
        entry: path.display().to_string(),
        reason,
    }
}
