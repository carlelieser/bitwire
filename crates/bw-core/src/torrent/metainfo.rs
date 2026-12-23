//! A torrent as the engine holds it: a `.torrent` file (BEP 3, BEP 52) or
//! the info dictionary peers sent for a magnet link (BEP 9), checked
//! against every bound in `limits`.

use std::collections::HashMap;
use std::ops::Range;

use super::bencode::{Dict, Value, decode};
use super::error::{MetainfoError, MetainfoErrorKind};
use super::files::Attributes;
use super::info::{Info, parse_info};
use super::info_hash::{InfoHashes, TorrentVersion};
use super::limits::{DECODE, MAX_METAINFO_BYTES};
use super::merkle::{Node, root_of_layer};
use super::trackers::{Trackers, web_seeds_of_torrent};

/// One file of a torrent, in the torrent's own order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TorrentFile {
    /// Where the file goes below the job's folder, its first component the
    /// torrent's name; empty for a file that is never written (padding or
    /// a symlink).
    pub path: Vec<String>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metainfo {
    info_hashes: InfoHashes,
    name: String,
    piece_length: u64,
    piece_count: u64,
    files: Vec<TorrentFile>,
    trackers: Trackers,
    web_seeds: Vec<String>,
    is_private: bool,
    info_span: Range<usize>,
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
        let root = top_dict(bytes)?;
        let info = root
            .dict("info")
            .ok_or_else(|| error(MetainfoErrorKind::MissingInfo))?;
        let checked = parse_info(info)?;
        let span = info.span();
        let info_hashes = InfoHashes::of_info(&bytes[span.clone()], checked.version);
        if let Some(layers) = root.dict("piece layers") {
            check_piece_layers(&checked, layers)?;
        }
        Ok(Self::new(checked, info_hashes, span).with_sources(&root))
    }

    /// Checks an info dictionary peers sent for a magnet link; it carries
    /// no trackers, and v2 piece layers come from peers later.
    pub fn from_info(bytes: &[u8]) -> Result<Self, MetainfoError> {
        let info = top_dict(bytes)?;
        let checked = parse_info(&info)?;
        let info_hashes = InfoHashes::of_info(bytes, checked.version);
        Ok(Self::new(checked, info_hashes, 0..bytes.len()))
    }

    fn new(info: Info, info_hashes: InfoHashes, info_span: Range<usize>) -> Self {
        Self {
            info_hashes,
            name: info.name,
            piece_length: info.piece_length,
            piece_count: info.piece_count,
            files: info.files,
            trackers: Trackers::default(),
            web_seeds: Vec::new(),
            is_private: false,
            info_span,
        }
    }

    fn with_sources(mut self, root: &Dict<'_>) -> Self {
        self.trackers = Trackers::of_torrent(root);
        self.web_seeds = web_seeds_of_torrent(root);
        let info = root.dict("info");
        self.is_private = info.and_then(|info| info.integer("private")) == Some(1);
        self
    }

    pub fn info_hashes(&self) -> InfoHashes {
        self.info_hashes
    }

    pub fn version(&self) -> TorrentVersion {
        self.info_hashes.version()
    }

    /// The torrent's name, cleaned as a file name is.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn piece_length(&self) -> u64 {
        self.piece_length
    }

    pub fn piece_count(&self) -> u64 {
        self.piece_count
    }

    pub fn files(&self) -> &[TorrentFile] {
        &self.files
    }

    /// The bytes of the files that are written.
    pub fn total_size(&self) -> u64 {
        self.files
            .iter()
            .filter(|file| file.is_written())
            .map(|file| file.size)
            .sum()
    }

    pub fn trackers(&self) -> &Trackers {
        &self.trackers
    }

    pub fn web_seeds(&self) -> &[String] {
        &self.web_seeds
    }

    /// BEP 27: peers come from its trackers only, never DHT, PEX, or LSD.
    pub fn is_private(&self) -> bool {
        self.is_private
    }

    /// Where the info dictionary lies in the parsed bytes.
    pub fn info_span(&self) -> Range<usize> {
        self.info_span.clone()
    }
}

/// Every v2 file larger than a piece has a layer of one SHA-256 per piece
/// that hashes to its `pieces root`.
fn check_piece_layers(info: &Info, layers: &Dict<'_>) -> Result<(), MetainfoError> {
    let by_root: HashMap<&[u8], &[u8]> = layers
        .entries()
        .iter()
        .filter_map(|(root, value)| match value {
            Value::Bytes(layer) => Some((*root, *layer)),
            _ => None,
        })
        .collect();
    let larger = info
        .files
        .iter()
        .enumerate()
        .filter(|(_, file)| file.size > info.piece_length);
    for (index, file) in larger {
        let Some(root) = file.pieces_root else { continue };
        let layer = by_root.get(root.as_slice()).copied().unwrap_or_default();
        let pieces = file.size.div_ceil(info.piece_length);
        let has_one_per_piece = u64::try_from(layer.len()).ok() == Some(pieces * 32);
        let nodes: Vec<Node> = layer
            .chunks_exact(32)
            .filter_map(|node| node.try_into().ok())
            .collect();
        if !has_one_per_piece || root_of_layer(&nodes, info.piece_length) != Some(root) {
            return Err(MetainfoError::at(MetainfoErrorKind::InvalidPieceLayers, index));
        }
    }
    Ok(())
}
