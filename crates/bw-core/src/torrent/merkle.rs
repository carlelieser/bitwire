//! v2's hash trees (BEP 52): a file's `pieces root` is the root of a
//! SHA-256 tree over its 16 KiB blocks, and its piece layer is the row of
//! that tree whose nodes each cover one piece.

use sha2::{Digest as _, Sha256};

/// The size of a leaf of the tree.
pub const BLOCK: u64 = 16 * 1024;

/// One node of a tree.
pub type Node = [u8; 32];

fn parent(left: &Node, right: &Node) -> Node {
    let mut hasher = Sha256::new();
    hasher.update(left);
    hasher.update(right);
    hasher.finalize().into()
}

/// The node over a piece that lies wholly past a file's end: its blocks
/// hash as zeros, as BEP 52 pads the tree.
fn padding(piece_length: u64) -> Node {
    let mut node = [0; 32];
    let mut covers = BLOCK;
    while covers < piece_length {
        node = parent(&node, &node);
        covers *= 2;
    }
    node
}

/// The root of the tree whose row at piece level is `layer`, padded to a
/// power of two; `None` for an empty layer.
pub fn root_of_layer(layer: &[Node], piece_length: u64) -> Option<Node> {
    if layer.is_empty() {
        return None;
    }
    let mut row = layer.to_vec();
    let mut pad = padding(piece_length);
    while row.len() > 1 {
        if row.len() % 2 == 1 {
            row.push(pad);
        }
        row = row.chunks(2).map(|pair| parent(&pair[0], &pair[1])).collect();
        pad = parent(&pad, &pad);
    }
    row.pop()
}

/// The root of the tree over `blocks`, the 16 KiB block hashes of a file
/// of one piece or less, padded with zero leaves to a power of two.
pub fn root_of_blocks(blocks: &[Node]) -> Option<Node> {
    if blocks.is_empty() {
        return None;
    }
    let mut row = blocks.to_vec();
    row.resize(blocks.len().next_power_of_two(), [0; 32]);
    while row.len() > 1 {
        row = row.chunks(2).map(|pair| parent(&pair[0], &pair[1])).collect();
    }
    row.pop()
}

/// The layer of a file whose blocks hash to `blocks`: one node per piece.
pub fn layer_of_blocks(blocks: &[Node], piece_length: u64) -> Vec<Node> {
    let leaves_per_piece = usize::try_from(piece_length / BLOCK).unwrap_or(1).max(1);
    blocks
        .chunks(leaves_per_piece)
        .map(|piece| {
            let mut row = piece.to_vec();
            row.resize(leaves_per_piece, [0; 32]);
            while row.len() > 1 {
                row = row.chunks(2).map(|pair| parent(&pair[0], &pair[1])).collect();
            }
            row[0]
        })
        .collect()
}

/// The hash of one block of data, a leaf of the tree.
pub fn block_hash(block: &[u8]) -> Node {
    Sha256::digest(block).into()
}
