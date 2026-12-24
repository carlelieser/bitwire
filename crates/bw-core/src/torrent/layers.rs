//! v2 piece layers (BEP 52): a `.torrent`'s `piece layers` hold, for each
//! file larger than a piece, one SHA-256 per piece that hashes up to the
//! file's `pieces root`.

use std::collections::{BTreeMap, HashMap};

use bytes::Bytes;

use super::bencode::{Dict, Value};
use super::error::{MetainfoError, MetainfoErrorKind};
use super::info::Info;
use super::merkle::{Node, root_of_layer};

/// The layer of each file that has one, by the file's index.
pub(crate) type PieceLayers = BTreeMap<usize, Bytes>;

/// Every v2 file larger than a piece has a layer that hashes to its
/// `pieces root`; the layers are kept, copied out of `layers`.
pub(crate) fn check_piece_layers(info: &Info<'_>, layers: &Dict<'_>) -> Result<PieceLayers, MetainfoError> {
    let by_root: HashMap<&[u8], &[u8]> = layers
        .entries()
        .iter()
        .filter_map(|(root, value)| match value {
            Value::Bytes(layer) => Some((*root, *layer)),
            _ => None,
        })
        .collect();
    let mut kept = PieceLayers::new();
    let larger = info
        .files
        .iter()
        .enumerate()
        .filter(|(_, file)| file.size > info.piece_length);
    for (index, file) in larger {
        let Some(root) = file.pieces_root else { continue };
        let layer = by_root.get(root.as_slice()).copied().unwrap_or_default();
        if !is_layer_of(layer, file.size, info.piece_length, root) {
            return Err(MetainfoError::at(MetainfoErrorKind::InvalidPieceLayers, index));
        }
        kept.insert(index, Bytes::copy_from_slice(layer));
    }
    Ok(kept)
}

fn is_layer_of(layer: &[u8], size: u64, piece_length: u64, root: Node) -> bool {
    let pieces = size.div_ceil(piece_length);
    let has_one_per_piece = u64::try_from(layer.len()).ok() == Some(pieces * 32);
    let nodes: Vec<Node> = layer
        .chunks_exact(32)
        .filter_map(|node| node.try_into().ok())
        .collect();
    has_one_per_piece && root_of_layer(&nodes, piece_length) == Some(root)
}
