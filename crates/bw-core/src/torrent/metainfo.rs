//! A torrent as the engine holds it: a `.torrent` file (BEP 3, BEP 52) or
//! the info dictionary peers sent for a magnet link (BEP 9), checked
//! against every bound in `limits`. It keeps the info dictionary's bytes
//! as they were sent and the v2 piece layers, which is all a swarm needs
//! to join; trackers and web seeds are `Sources`, which only the engine
//! uses (FEATURES F-2.10, "Trackers and web seeds").

use std::ops::Range;

use bytes::Bytes;
use sha1::Sha1;
use sha2::{Digest as _, Sha256};

use super::bencode::{Dict, Value, decode};
use super::error::{MetainfoError, MetainfoErrorKind};
use super::files::Attributes;
use super::info::{Info, parse_info};
use super::info_hash::InfoHashes;
use super::layers::{PieceLayers, check_piece_layers};
use super::layout::{Folders, Placed};
use super::limits::{DECODE, MAX_METAINFO_BYTES};
use super::trackers::Sources;

mod view;

/// One file of a torrent, in the torrent's own order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TorrentFile {
    /// Where the file goes below the job's folder, in the torrent's
    /// [`Folders`]; `None` for a file that is never written (padding or a
    /// symlink). [`Metainfo::path`] spells it out.
    pub place: Option<Placed>,
    pub size: u64,
    /// Where the file starts in the torrent's piece space.
    pub offset: u64,
    pub attributes: Attributes,
    /// The root of its v2 hash tree; `None` in a v1 torrent and for an
    /// empty file.
    pub pieces_root: Option<[u8; 32]>,
}

impl TorrentFile {
    /// Whether the file has bytes on disk: padding is zeros no one keeps,
    /// and a symlink could lead out of the job's folder.
    pub fn is_written(&self) -> bool {
        !(self.attributes.is_padding || self.attributes.is_symlink)
    }
}

/// A checked torrent.
#[derive(Clone, PartialEq, Eq)]
pub struct Metainfo {
    info_hashes: InfoHashes,
    name: String,
    piece_length: u64,
    piece_count: u64,
    files: Vec<TorrentFile>,
    folders: Folders,
    is_private: bool,
    /// The info dictionary, byte for byte as it was hashed.
    info: Bytes,
    /// Where v1's `pieces` lie in `info`.
    v1_pieces: Option<Range<usize>>,
    piece_layers: PieceLayers,
}

fn error(kind: MetainfoErrorKind) -> MetainfoError {
    MetainfoError::new(kind)
}

fn top_dict<'a>(bytes: &'a [u8]) -> Result<Dict<'a>, MetainfoError> {
    if bytes.len() > MAX_METAINFO_BYTES {
        return Err(error(MetainfoErrorKind::TooLarge));
    }
    match decode(bytes, DECODE)? {
        Value::Dict(dict) => Ok(dict),
        _ => Err(error(MetainfoErrorKind::NotADictionary)),
    }
}

impl Metainfo {
    /// Checks the bytes of a `.torrent` file.
    pub fn parse(bytes: &[u8]) -> Result<Self, MetainfoError> {
        Self::parse_with_sources(bytes).map(|(torrent, _)| torrent)
    }

    /// Checks the bytes of a `.torrent` file, and reads the trackers and
    /// web seeds it names.
    pub fn parse_with_sources(bytes: &[u8]) -> Result<(Self, Sources), MetainfoError> {
        let root = top_dict(bytes)?;
        let info = root
            .dict("info")
            .ok_or_else(|| error(MetainfoErrorKind::MissingInfo))?;
        let checked = parse_info(info)?;
        let layers = match root.dict("piece layers") {
            Some(layers) => check_piece_layers(&checked, layers)?,
            None => PieceLayers::new(),
        };
        let raw = &bytes[info.span()];
        let info_hashes = InfoHashes::of_info(raw, checked.version);
        let torrent = Self::new(checked, info_hashes, raw).with_layers(layers);
        Ok((torrent, Sources::of_torrent(&root)))
    }

    /// Checks an info dictionary the engine itself stored for a magnet
    /// link once its hashes were checked; it carries no trackers, and v2
    /// piece layers come from peers. Bytes from anywhere else go through
    /// [`Metainfo::from_fetched_info`], which checks them against the
    /// hashes first.
    pub fn from_stored_info(bytes: &[u8]) -> Result<Self, MetainfoError> {
        Self::checked_info(bytes)
    }

    /// Checks an info dictionary peers sent for the torrent `named` names
    /// (BEP 9): its bytes are hashed as sent and compared with every hash
    /// named before any of them is decoded, and the torrent they hold must
    /// carry each of those hashes.
    pub fn from_fetched_info(bytes: &[u8], named: &InfoHashes) -> Result<Self, MetainfoError> {
        if bytes.len() > MAX_METAINFO_BYTES {
            return Err(error(MetainfoErrorKind::TooLarge));
        }
        let is_v1_mismatch = named
            .v1()
            .is_some_and(|v1| <[u8; 20]>::from(Sha1::digest(bytes)) != v1);
        let is_v2_mismatch = named
            .v2()
            .is_some_and(|v2| <[u8; 32]>::from(Sha256::digest(bytes)) != v2);
        if is_v1_mismatch || is_v2_mismatch {
            return Err(error(MetainfoErrorKind::InfoHashMismatch));
        }
        let torrent = Self::checked_info(bytes)?;
        if !torrent.info_hashes.is_same_torrent(named) {
            return Err(error(MetainfoErrorKind::InfoHashMismatch));
        }
        Ok(torrent)
    }

    fn checked_info(bytes: &[u8]) -> Result<Self, MetainfoError> {
        let info = top_dict(bytes)?;
        let checked = parse_info(&info)?;
        let info_hashes = InfoHashes::of_info(bytes, checked.version);
        Ok(Self::new(checked, info_hashes, bytes))
    }

    fn new(info: Info<'_>, info_hashes: InfoHashes, raw: &[u8]) -> Self {
        Self {
            v1_pieces: info.v1_pieces.map(|pieces| range_in(raw, pieces)),
            info_hashes,
            name: info.name,
            piece_length: info.piece_length,
            piece_count: info.piece_count,
            files: info.files,
            folders: info.folders,
            is_private: info.is_private,
            info: Bytes::copy_from_slice(raw),
            piece_layers: PieceLayers::new(),
        }
    }

    fn with_layers(mut self, layers: PieceLayers) -> Self {
        self.piece_layers = layers;
        self
    }
}

/// Where `inner`, a slice of `outer`, lies in it.
fn range_in(outer: &[u8], inner: &[u8]) -> Range<usize> {
    let start = (inner.as_ptr() as usize).saturating_sub(outer.as_ptr() as usize);
    start..start + inner.len()
}
