//! The file lists of an info dictionary as sent: v1's `files` (or its
//! single `length`) and v2's `file tree` (BEP 3, BEP 47, BEP 52).

use super::bencode::{Dict, Value};
use super::error::{MetainfoError, MetainfoErrorKind};
use super::limits::{MAX_FILES, MAX_PATH_BYTES, MAX_PATH_COMPONENTS, MAX_PATH_DEPTH};

/// What BEP 47's `attr` says about a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attributes {
    /// Filler that aligns the next file to a piece; never written.
    pub is_padding: bool,
    pub is_executable: bool,
    pub is_hidden: bool,
    /// A link to another path; never written, as no file a torrent names
    /// may lead out of the job's folder.
    pub is_symlink: bool,
}

/// One file as the torrent lists it, its path below the torrent's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListedFile<'a> {
    pub components: Vec<&'a [u8]>,
    pub size: u64,
    pub attributes: Attributes,
    pub pieces_root: Option<[u8; 32]>,
}

fn invalid(file: usize) -> MetainfoError {
    MetainfoError::at(MetainfoErrorKind::InvalidFile, file)
}

fn size_of(dict: &Dict<'_>, file: usize) -> Result<u64, MetainfoError> {
    let length = dict.integer("length").ok_or_else(|| invalid(file))?;
    let size = u64::try_from(length).map_err(|_| invalid(file))?;
    if attributes(dict).is_symlink && size > 0 {
        return Err(MetainfoError::at(MetainfoErrorKind::SymlinkWithData, file));
    }
    Ok(size)
}

/// What the files' paths add up to so far, each file's counted whole.
#[derive(Default)]
struct PathBudget {
    components: usize,
    bytes: usize,
}

impl PathBudget {
    fn charge(&mut self, components: &[&[u8]]) -> Result<(), MetainfoError> {
        self.components += components.len();
        self.bytes += components.iter().map(|component| component.len()).sum::<usize>();
        if self.components > MAX_PATH_COMPONENTS || self.bytes > MAX_PATH_BYTES {
            return Err(MetainfoError::new(MetainfoErrorKind::PathsTooLong));
        }
        Ok(())
    }
}

fn attributes(dict: &Dict<'_>) -> Attributes {
    let flags = dict.bytes("attr").unwrap_or_default();
    Attributes {
        is_padding: flags.contains(&b'p'),
        is_executable: flags.contains(&b'x'),
        is_hidden: flags.contains(&b'h'),
        is_symlink: flags.contains(&b'l'),
    }
}

/// v1's files: the `files` list, or one file named by the torrent itself.
pub(crate) fn v1_files<'a>(info: &Dict<'a>) -> Result<Option<Vec<ListedFile<'a>>>, MetainfoError> {
    if let Some(items) = info.list("files") {
        return v1_list(items).map(Some);
    }
    if info.get("length").is_none() {
        return Ok(None);
    }
    let single = ListedFile {
        components: Vec::new(),
        size: size_of(info, 0)?,
        attributes: attributes(info),
        pieces_root: None,
    };
    Ok(Some(vec![single]))
}

fn v1_list<'a>(items: &[Value<'a>]) -> Result<Vec<ListedFile<'a>>, MetainfoError> {
    if items.len() > MAX_FILES {
        return Err(MetainfoError::new(MetainfoErrorKind::TooManyFiles));
    }
    let mut files = Vec::with_capacity(items.len());
    let mut budget = PathBudget::default();
    for (index, item) in items.iter().enumerate() {
        let Value::Dict(dict) = item else {
            return Err(invalid(index));
        };
        let file = v1_file(dict, index)?;
        budget.charge(&file.components)?;
        files.push(file);
    }
    Ok(files)
}

fn v1_file<'a>(dict: &Dict<'a>, index: usize) -> Result<ListedFile<'a>, MetainfoError> {
    let path = dict
        .list("path.utf-8")
        .or_else(|| dict.list("path"))
        .ok_or_else(|| invalid(index))?;
    if path.len() > MAX_PATH_DEPTH + 1 {
        return Err(MetainfoError::at(MetainfoErrorKind::PathTooDeep, index));
    }
    let components = path
        .iter()
        .map(|component| match component {
            Value::Bytes(bytes) => Ok(*bytes),
            _ => Err(invalid(index)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ListedFile {
        components,
        size: size_of(dict, index)?,
        attributes: attributes(dict),
        pieces_root: None,
    })
}

/// v2's files, in the tree's order, which BEP 52 makes the order of
/// their keys.
pub(crate) fn v2_files<'a>(info: &Dict<'a>) -> Result<Option<Vec<ListedFile<'a>>>, MetainfoError> {
    let Some(tree) = info.dict("file tree") else {
        return Ok(None);
    };
    let mut walk = TreeWalk {
        files: Vec::new(),
        path: Vec::new(),
        budget: PathBudget::default(),
    };
    walk.folder(tree)?;
    if walk.files.is_empty() {
        return Err(MetainfoError::new(MetainfoErrorKind::MissingFiles));
    }
    Ok(Some(walk.files))
}

struct TreeWalk<'a> {
    files: Vec<ListedFile<'a>>,
    path: Vec<&'a [u8]>,
    budget: PathBudget,
}

fn tree_error() -> MetainfoError {
    MetainfoError::new(MetainfoErrorKind::InvalidFileTree)
}

impl<'a> TreeWalk<'a> {
    fn folder(&mut self, folder: &Dict<'a>) -> Result<(), MetainfoError> {
        if self.path.len() > MAX_PATH_DEPTH {
            return Err(MetainfoError::at(
                MetainfoErrorKind::PathTooDeep,
                self.files.len(),
            ));
        }
        // BEP 52 orders a folder's entries by name, and that order is the
        // files' order: a tree out of order gives two readers two orders.
        if !folder.is_sorted() {
            return Err(tree_error());
        }
        for (name, entry) in folder.entries() {
            let Value::Dict(entry) = entry else {
                return Err(tree_error());
            };
            let leaf = entry.dict("");
            let is_mixed = leaf.is_some() && entry.entries().len() != 1;
            if name.is_empty() || is_mixed {
                return Err(tree_error());
            }
            self.path.push(name);
            match leaf {
                Some(leaf) => self.file(leaf)?,
                None => self.folder(entry)?,
            }
            self.path.pop();
        }
        Ok(())
    }

    fn file(&mut self, leaf: &Dict<'a>) -> Result<(), MetainfoError> {
        let index = self.files.len();
        if index >= MAX_FILES {
            return Err(MetainfoError::new(MetainfoErrorKind::TooManyFiles));
        }
        let size = size_of(leaf, index)?;
        self.budget.charge(&self.path)?;
        let pieces_root = match leaf.bytes("pieces root") {
            Some(root) => Some(<[u8; 32]>::try_from(root).map_err(|_| invalid(index))?),
            None if size > 0 => return Err(invalid(index)),
            None => None,
        };
        self.files.push(ListedFile {
            components: self.path.clone(),
            size,
            attributes: attributes(leaf),
            pieces_root,
        });
        Ok(())
    }
}
