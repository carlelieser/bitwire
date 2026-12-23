//! An info dictionary checked and laid out: what a `.torrent` holds and
//! what peers send for a magnet link (BEP 9).

use super::bencode::Dict;
use super::error::{MetainfoError, MetainfoErrorKind};
use super::files::{ListedFile, v1_files, v2_files};
use super::info_hash::TorrentVersion;
use super::layout::{Folders, Layout, clean_component};
use super::limits::{MAX_PIECE_LENGTH, MAX_PIECES, MIN_PIECE_LENGTH};
use super::metainfo::TorrentFile;

/// What the info dictionary says, checked.
pub(crate) struct Info<'a> {
    pub name: String,
    /// `private` is 1 (BEP 27).
    pub is_private: bool,
    /// v1's `pieces`, one SHA-1 per piece.
    pub v1_pieces: Option<&'a [u8]>,
    pub version: TorrentVersion,
    pub piece_length: u64,
    pub piece_count: u64,
    pub files: Vec<TorrentFile>,
    pub folders: Folders,
}

/// Where a torrent's files go below the job's folder: one file under the
/// torrent's name, or a folder of that name holding them.
enum Root<'a> {
    File(&'a str),
    Folder(&'a str),
}

fn error(kind: MetainfoErrorKind) -> MetainfoError {
    MetainfoError::new(kind)
}

pub(crate) fn parse_info<'a>(info: &Dict<'a>) -> Result<Info<'a>, MetainfoError> {
    let raw_name = info.bytes("name.utf-8").or_else(|| info.bytes("name"));
    let name = raw_name
        .and_then(clean_component)
        .ok_or_else(|| error(MetainfoErrorKind::MissingName))?;
    let piece_length = piece_length(info)?;
    let joining = Joining {
        piece_length,
        name: raw_name.unwrap_or_default(),
    };
    let (version, listed, is_single) = file_lists(info, joining)?;
    let (files, end) = place(&listed, version, piece_length)?;
    let piece_count = piece_count(end, piece_length)?;
    let v1_pieces = match version {
        TorrentVersion::V2 => None,
        _ => Some(v1_pieces(info, piece_count)?),
    };
    let root = if is_single {
        Root::File(&name)
    } else {
        Root::Folder(&name)
    };
    let (files, folders) = lay_out(files, &listed, root)?;
    Ok(Info {
        name,
        is_private: info.integer("private") == Some(1),
        v1_pieces,
        version,
        piece_length,
        piece_count,
        files,
        folders,
    })
}

/// What joining a hybrid's two file lists needs besides them.
#[derive(Clone, Copy)]
struct Joining<'a> {
    piece_length: u64,
    /// The torrent's name as sent: a single file's name in v2.
    name: &'a [u8],
}

/// The file list the torrent's pieces follow, its version, and whether it
/// is a single file.
fn file_lists<'a>(
    info: &Dict<'a>,
    joining: Joining<'_>,
) -> Result<(TorrentVersion, Vec<ListedFile<'a>>, bool), MetainfoError> {
    let v1 = v1_files(info)?;
    let v2 = match info.integer("meta version") {
        None => None,
        Some(2) => v2_files(info)?,
        Some(_) => return Err(error(MetainfoErrorKind::UnsupportedVersion)),
    };
    choose(v1, v2, joining)
}

/// How many pieces cover a piece space of `end` bytes.
fn piece_count(end: u64, piece_length: u64) -> Result<u64, MetainfoError> {
    if end == 0 {
        return Err(error(MetainfoErrorKind::MissingFiles));
    }
    let piece_count = end.div_ceil(piece_length);
    if piece_count > MAX_PIECES {
        return Err(error(MetainfoErrorKind::TooManyPieces));
    }
    Ok(piece_count)
}

fn piece_length(info: &Dict<'_>) -> Result<u64, MetainfoError> {
    let length = info
        .integer("piece length")
        .and_then(|length| u64::try_from(length).ok())
        .filter(|length| length.is_power_of_two())
        .filter(|length| (MIN_PIECE_LENGTH..=MAX_PIECE_LENGTH).contains(length));
    length.ok_or_else(|| error(MetainfoErrorKind::InvalidPieceLength))
}

/// The file list the torrent's pieces follow: v1's when it has one, with
/// a hybrid's v2 roots joined to it; and whether it is a single file.
fn choose<'a>(
    v1: Option<Vec<ListedFile<'a>>>,
    v2: Option<Vec<ListedFile<'a>>>,
    joining: Joining<'_>,
) -> Result<(TorrentVersion, Vec<ListedFile<'a>>, bool), MetainfoError> {
    match (v1, v2) {
        (Some(v1), None) => {
            let is_single = v1.len() == 1 && v1[0].components.is_empty();
            Ok((TorrentVersion::V1, v1, is_single))
        }
        (None, Some(v2)) => {
            let is_single = v2.len() == 1 && v2[0].components.len() == 1;
            Ok((TorrentVersion::V2, v2, is_single))
        }
        (Some(v1), Some(v2)) => {
            let is_single = v1.len() == 1 && v1[0].components.is_empty();
            let joined = join_hybrid(v1, &v2, joining)?;
            Ok((TorrentVersion::Hybrid, joined, is_single))
        }
        (None, None) => Err(error(MetainfoErrorKind::MissingFiles)),
    }
}

/// v1's files with v2's roots, when the v1 list is v2's files in order,
/// with the same attributes, each padded to a piece as BEP 52 asks; a
/// single-file v1 torrent's one file is v2's one file under the
/// torrent's name.
fn join_hybrid<'a>(
    mut v1: Vec<ListedFile<'a>>,
    v2: &[ListedFile<'a>],
    joining: Joining<'_>,
) -> Result<Vec<ListedFile<'a>>, MetainfoError> {
    let piece_length = joining.piece_length;
    let mismatch = || error(MetainfoErrorKind::HybridMismatch);
    let (v1_offsets, _) = offsets(&v1, TorrentVersion::V1, piece_length)?;
    let (v2_offsets, _) = offsets(v2, TorrentVersion::V2, piece_length)?;
    let data: Vec<usize> = (0..v1.len())
        .filter(|&index| !v1[index].attributes.is_padding)
        .collect();
    if data.len() != v2.len() {
        return Err(mismatch());
    }
    for (&index, (theirs, &their_offset)) in data.iter().zip(v2.iter().zip(&v2_offsets)) {
        let ours = &v1[index];
        let is_single_named = ours.components.is_empty() && theirs.components == [joining.name];
        let is_same_path = ours.components == theirs.components || is_single_named;
        let is_same_place = ours.size == theirs.size && v1_offsets[index] == their_offset;
        let is_same_file = is_same_place && ours.attributes == theirs.attributes;
        if !(is_same_path && is_same_file) {
            return Err(mismatch());
        }
        v1[index].pieces_root = theirs.pieces_root;
    }
    Ok(v1)
}

/// Where each file starts in the torrent's piece space, and where the
/// last ends. v2 starts every file on a piece.
fn offsets(
    listed: &[ListedFile<'_>],
    version: TorrentVersion,
    piece_length: u64,
) -> Result<(Vec<u64>, u64), MetainfoError> {
    let overflow = || error(MetainfoErrorKind::SizeOverflow);
    let mut at = 0_u64;
    let mut starts = Vec::with_capacity(listed.len());
    for file in listed {
        starts.push(at);
        at = at.checked_add(file.size).ok_or_else(overflow)?;
        if version == TorrentVersion::V2 {
            at = at.checked_next_multiple_of(piece_length).ok_or_else(overflow)?;
        }
    }
    if at > i64::MAX.unsigned_abs() {
        return Err(overflow());
    }
    Ok((starts, at))
}

fn place(
    listed: &[ListedFile<'_>],
    version: TorrentVersion,
    piece_length: u64,
) -> Result<(Vec<TorrentFile>, u64), MetainfoError> {
    let (starts, end) = offsets(listed, version, piece_length)?;
    let files = listed
        .iter()
        .zip(starts)
        .map(|(file, offset)| TorrentFile {
            place: None,
            size: file.size,
            offset,
            attributes: file.attributes,
            pieces_root: file.pieces_root,
        })
        .collect();
    Ok((files, end))
}

fn v1_pieces<'a>(info: &Dict<'a>, piece_count: u64) -> Result<&'a [u8], MetainfoError> {
    let pieces = info.bytes("pieces").unwrap_or_default();
    let expected = usize::try_from(piece_count.saturating_mul(20)).ok();
    if expected != Some(pieces.len()) {
        return Err(error(MetainfoErrorKind::InvalidPieces));
    }
    Ok(pieces)
}

/// Gives every file that is written a place below the job's folder.
fn lay_out(
    mut files: Vec<TorrentFile>,
    listed: &[ListedFile<'_>],
    root: Root<'_>,
) -> Result<(Vec<TorrentFile>, Folders), MetainfoError> {
    let mut layout = Layout::default();
    for (index, (file, given)) in files.iter_mut().zip(listed).enumerate() {
        if !file.is_written() {
            continue;
        }
        let placed = match root {
            Root::File(name) => Some(layout.place(&[name.to_owned()])),
            Root::Folder(name) => layout.place_listed(name, &given.components),
        };
        let placed = placed.ok_or_else(|| MetainfoError::at(MetainfoErrorKind::EmptyPath, index))?;
        file.place = Some(placed);
    }
    Ok((files, layout.into_folders()))
}
