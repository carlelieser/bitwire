use sha2::{Digest as _, Sha256};

pub const BLOCK: u64 = 16 * 1024;

pub type Node = [u8; 32];

fn parent(left: &Node, right: &Node) -> Node {
    let mut hasher = Sha256::new();
    hasher.update(left);
    hasher.update(right);
    hasher.finalize().into()
}

/// Its blocks hash as zeros, as BEP 52 pads the tree.
fn padding(piece_length: u64) -> Node {
    let mut node = [0; 32];
    let mut covers = BLOCK;
    while covers < piece_length {
        node = parent(&node, &node);
        covers *= 2;
    }
    node
}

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

pub fn block_hash(block: &[u8]) -> Node {
    Sha256::digest(block).into()
}
