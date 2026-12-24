//! Torrents made from file contents, for tests: v1, v2, and hybrid, with
//! real piece hashes, v2 hash trees, and piece layers. It shares no code
//! with `bw_core::torrent`, so a test of the core's parser checks it
//! against a second implementation of BEP 3 and BEP 52.

mod bencode;
pub mod fuzz;
mod tree;
pub mod upstream;

use std::collections::BTreeMap;

use sha1::{Digest as _, Sha1};
use sha2::Sha256;

pub use self::bencode::Bencode;
use self::tree::FileTree;

/// The BitTorrent versions a built torrent speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    V1,
    V2,
    Hybrid,
}

/// One file: its path below the torrent's name, as raw components, and
/// its bytes.
#[derive(Clone, Debug)]
pub struct File {
    pub path: Vec<Vec<u8>>,
    pub data: Vec<u8>,
}

/// Builds a `.torrent`. A v1 torrent lists its files in the order added; a
/// v2 or hybrid one in path order, as BEP 52's file tree orders them, and
/// a hybrid's v1 list in that same order.
#[derive(Clone, Debug)]
pub struct TorrentBuilder {
    name: Vec<u8>,
    version: Version,
    piece_length: u64,
    files: Vec<File>,
    single: Option<Vec<u8>>,
    trackers: Vec<String>,
    is_private: bool,
}

impl TorrentBuilder {
    pub fn new(name: &str, version: Version) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            version,
            piece_length: 16 * 1024,
            files: Vec::new(),
            single: None,
            trackers: Vec::new(),
            is_private: false,
        }
    }

    #[must_use]
    pub fn piece_length(mut self, bytes: u64) -> Self {
        self.piece_length = bytes;
        self
    }

    /// A file at `path` (components below the torrent's name).
    #[must_use]
    pub fn file(self, path: &[&str], data: Vec<u8>) -> Self {
        let raw = path.iter().map(|part| part.as_bytes().to_vec()).collect();
        self.raw_file(raw, data)
    }

    /// A file whose path components are any bytes.
    #[must_use]
    pub fn raw_file(mut self, path: Vec<Vec<u8>>, data: Vec<u8>) -> Self {
        self.files.push(File { path, data });
        self
    }

    /// A single-file torrent: the file is the torrent's name.
    #[must_use]
    pub fn single(mut self, data: Vec<u8>) -> Self {
        self.single = Some(data);
        self
    }

    #[must_use]
    pub fn tracker(mut self, url: &str) -> Self {
        self.trackers.push(url.to_owned());
        self
    }

    #[must_use]
    pub fn private(mut self) -> Self {
        self.is_private = true;
        self
    }

    /// The torrent's bytes.
    pub fn build(&self) -> Vec<u8> {
        self.root().encode()
    }

    /// The torrent as a value, to change before encoding.
    pub fn root(&self) -> Bencode {
        let info = self.info();
        let mut root = BTreeMap::new();
        if let Some(first) = self.trackers.first() {
            root.insert(b"announce".to_vec(), Bencode::text(first));
            let tier = self.trackers.iter().map(|url| Bencode::text(url)).collect();
            root.insert(
                b"announce-list".to_vec(),
                Bencode::List(vec![Bencode::List(tier)]),
            );
        }
        if self.version != Version::V1 {
            root.insert(b"piece layers".to_vec(), self.piece_layers());
        }
        root.insert(b"info".to_vec(), info);
        Bencode::Dict(root)
    }

    /// The info dictionary as encoded.
    pub fn info_bytes(&self) -> Vec<u8> {
        self.info().encode()
    }

    /// The SHA-1 and SHA-256 of the info dictionary as encoded.
    pub fn info_hashes(&self) -> ([u8; 20], [u8; 32]) {
        let info = self.info_bytes();
        (Sha1::digest(&info).into(), Sha256::digest(&info).into())
    }

    fn info(&self) -> Bencode {
        let mut info = BTreeMap::new();
        info.insert(b"name".to_vec(), Bencode::Bytes(self.name.clone()));
        info.insert(
            b"piece length".to_vec(),
            Bencode::Integer(self.piece_length as i64),
        );
        if self.version != Version::V2 {
            self.add_v1(&mut info);
        }
        if self.version != Version::V1 {
            info.insert(b"meta version".to_vec(), Bencode::Integer(2));
            info.insert(b"file tree".to_vec(), self.tree().info_value());
        }
        if self.is_private {
            info.insert(b"private".to_vec(), Bencode::Integer(1));
        }
        Bencode::Dict(info)
    }

    /// The files as v2 lists them: the single file under the torrent's name.
    fn v2_files(&self) -> Vec<File> {
        match &self.single {
            Some(data) => vec![File {
                path: vec![self.name.clone()],
                data: data.clone(),
            }],
            None => self.listed(),
        }
    }

    /// The files in the order every list of the torrent gives them.
    fn listed(&self) -> Vec<File> {
        let mut files = self.files.clone();
        if self.version != Version::V1 {
            files.sort_by(|one, other| one.path.cmp(&other.path));
        }
        files
    }

    fn tree(&self) -> FileTree {
        FileTree::new(&self.v2_files(), self.piece_length)
    }

    fn piece_layers(&self) -> Bencode {
        Bencode::Dict(self.tree().piece_layers())
    }

    fn add_v1(&self, info: &mut BTreeMap<Vec<u8>, Bencode>) {
        let is_hybrid = self.version == Version::Hybrid;
        let (listed, stream) = match &self.single {
            Some(data) => {
                info.insert(b"length".to_vec(), Bencode::Integer(data.len() as i64));
                (Vec::new(), data.clone())
            }
            None => v1_list(&self.listed(), self.piece_length, is_hybrid),
        };
        if self.single.is_none() {
            info.insert(b"files".to_vec(), Bencode::List(listed));
        }
        let pieces: Vec<u8> = stream
            .chunks(self.piece_length as usize)
            .flat_map(|piece| Sha1::digest(piece).to_vec())
            .collect();
        info.insert(b"pieces".to_vec(), Bencode::Bytes(pieces));
    }
}

/// v1's file list, with a padding file after each file but the last when
/// `is_padded`, and the bytes its pieces hash.
fn v1_list(files: &[File], piece_length: u64, is_padded: bool) -> (Vec<Bencode>, Vec<u8>) {
    let mut listed = Vec::new();
    let mut stream = Vec::new();
    for (index, file) in files.iter().enumerate() {
        listed.push(v1_entry(&file.path, file.data.len() as u64, None));
        stream.extend_from_slice(&file.data);
        let gap = (piece_length - stream.len() as u64 % piece_length) % piece_length;
        let is_last = index + 1 == files.len();
        if is_padded && !is_last && gap > 0 {
            let path = vec![b".pad".to_vec(), gap.to_string().into_bytes()];
            listed.push(v1_entry(&path, gap, Some("p")));
            stream.resize(stream.len() + gap as usize, 0);
        }
    }
    (listed, stream)
}

fn v1_entry(path: &[Vec<u8>], length: u64, attr: Option<&str>) -> Bencode {
    let mut entry = BTreeMap::new();
    entry.insert(b"length".to_vec(), Bencode::Integer(length as i64));
    let components = path.iter().map(|part| Bencode::Bytes(part.clone())).collect();
    entry.insert(b"path".to_vec(), Bencode::List(components));
    if let Some(attr) = attr {
        entry.insert(b"attr".to_vec(), Bencode::text(attr));
    }
    Bencode::Dict(entry)
}
