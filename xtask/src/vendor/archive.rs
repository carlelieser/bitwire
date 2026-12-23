//! Checking an archive against its pin, then unpacking the parts of it
//! that are pinned, as plain files and folders only.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest as _, Sha256};
use tar::EntryType;

use super::{Source, VendorError};

/// Checks the archive's size and SHA-256 against its pin.
pub fn verify(source: &Source, archive: &Path) -> Result<(), VendorError> {
    let file = File::open(archive).map_err(|error| VendorError::io("open", archive, &error))?;
    let size = file
        .metadata()
        .map_err(|error| VendorError::io("read", archive, &error))?
        .len();
    if size != source.bytes {
        return Err(VendorError::Size {
            source: source.name.clone(),
            expected: source.bytes,
            actual: size,
        });
    }
    let actual = sha256_of(file).map_err(|error| VendorError::io("read", archive, &error))?;
    if actual != source.sha256 {
        return Err(VendorError::Checksum {
            source: source.name.clone(),
            expected: source.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

fn sha256_of(mut file: File) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Unpacks the kept parts of a verified archive into `vendor/<name>`,
/// replacing what was there only once every entry is unpacked.
pub fn unpack(source: &Source, archive: &Path, vendor: &Path) -> Result<(), VendorError> {
    let staging = vendor.join(format!(".unpacking-{}", source.name));
    remove_folder(&staging)?;
    fs::create_dir_all(&staging).map_err(|error| VendorError::io("create", &staging, &error))?;
    unpack_entries(source, archive, &staging)?;
    let target = vendor.join(&source.name);
    let stamp = super::stamp_path(source, vendor);
    if stamp.exists() {
        fs::remove_file(&stamp).map_err(|error| VendorError::io("remove", &stamp, &error))?;
    }
    remove_folder(&target)?;
    fs::rename(&staging, &target).map_err(|error| VendorError::io("rename", &staging, &error))
}

fn remove_folder(folder: &Path) -> Result<(), VendorError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(VendorError::io("remove", folder, &error))
        }
        _ => Ok(()),
    }
}

fn unpack_entries(source: &Source, archive: &Path, staging: &Path) -> Result<(), VendorError> {
    let file = File::open(archive).map_err(|error| VendorError::io("open", archive, &error))?;
    let mut entries = tar::Archive::new(GzDecoder::new(BufReader::new(file)));
    let read_error = |error: io::Error| VendorError::io("unpack", archive, &error);
    for entry in entries.entries().map_err(read_error)? {
        let mut entry = entry.map_err(read_error)?;
        let kind = entry.header().entry_type();
        if kind == EntryType::XGlobalHeader {
            continue;
        }
        let path = entry.path().map_err(read_error)?.into_owned();
        let Some(relative) = kept(source, &path)? else {
            continue;
        };
        let destination = staging.join(relative);
        match kind {
            EntryType::Directory => fs::create_dir_all(&destination)
                .map_err(|error| VendorError::io("create", &destination, &error))?,
            EntryType::Regular | EntryType::Continuous => write_file(&mut entry, &destination)?,
            _ => return Err(refused(source, &path, "only files and folders are unpacked")),
        }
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
