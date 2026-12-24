//! BEP 52 hash trees, built whole: every leaf of the padded tree hashed,
//! every row kept.

use std::collections::BTreeMap;

use sha2::{Digest as _, Sha256};

use super::{Bencode, File};

const BLOCK: usize = 16 * 1024;

type Node = [u8; 32];

/// The rows of a file's tree, leaves first.
fn rows(data: &[u8], piece_length: u64) -> Vec<Vec<Node>> {
    let blocks_per_piece = piece_length as usize / BLOCK;
    let mut leaves: Vec<Node> = data
        .chunks(BLOCK)
        .map(|block| Sha256::digest(block).into())
        .collect();
    let pieces = data.len().div_ceil(piece_length as usize);
    let width = if pieces > 1 {
        pieces.next_power_of_two() * blocks_per_piece
    } else {
        leaves.len().next_power_of_two()
    };
    leaves.resize(width, [0; 32]);
    let mut rows = vec![leaves];
    while rows.last().map_or(0, Vec::len) > 1 {
        let next = rows[rows.len() - 1]
            .chunks(2)
            .map(|pair| {
                let mut hasher = Sha256::new();
                hasher.update(pair[0]);
                hasher.update(pair[1]);
                hasher.finalize().into()
            })
            .collect();
        rows.push(next);
    }
    rows
}

struct Hashed {
    path: Vec<Vec<u8>>,
    size: usize,
    root: Option<Node>,
    layer: Option<Vec<u8>>,
}

pub struct FileTree(Vec<Hashed>);

impl FileTree {
    pub fn new(files: &[File], piece_length: u64) -> Self {
        let blocks_per_piece = piece_length as usize / BLOCK;
        let hashed = files
            .iter()
            .map(|file| {
                if file.data.is_empty() {
                    return Hashed {
                        path: file.path.clone(),
                        size: 0,
                        root: None,
                        layer: None,
                    };
                }
                let rows = rows(&file.data, piece_length);
                let pieces = file.data.len().div_ceil(piece_length as usize);
                let layer = (pieces > 1).then(|| {
                    let height = blocks_per_piece.trailing_zeros() as usize;
                    rows[height][..pieces].iter().flatten().copied().collect()
                });
                Hashed {
                    path: file.path.clone(),
                    size: file.data.len(),
                    root: rows.last().map(|row| row[0]),
                    layer,
                }
            })
            .collect();
        Self(hashed)
    }

    pub fn info_value(&self) -> Bencode {
        let mut tree = Bencode::Dict(BTreeMap::new());
        for file in &self.0 {
            let mut leaf = BTreeMap::new();
            leaf.insert(b"length".to_vec(), Bencode::Integer(file.size as i64));
            if let Some(root) = file.root {
                leaf.insert(b"pieces root".to_vec(), Bencode::Bytes(root.to_vec()));
            }
            let mut node = BTreeMap::new();
            node.insert(Vec::new(), Bencode::Dict(leaf));
            insert(&mut tree, &file.path, Bencode::Dict(node));
        }
        tree
    }

    pub fn piece_layers(&self) -> BTreeMap<Vec<u8>, Bencode> {
        self.0
            .iter()
            .filter_map(|file| Some((file.root?.to_vec(), Bencode::Bytes(file.layer.clone()?))))
            .collect()
    }
}

fn insert(tree: &mut Bencode, path: &[Vec<u8>], leaf: Bencode) {
    let Bencode::Dict(entries) = tree else { return };
    match path {
        [] => {}
        [name] => {
            entries.insert(name.clone(), leaf);
        }
        [folder, rest @ ..] => {
            let child = entries
                .entry(folder.clone())
                .or_insert_with(|| Bencode::Dict(BTreeMap::new()));
            insert(child, rest, leaf);
        }
    }
}
