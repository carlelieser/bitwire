//! The torrent libtorrent is given: what the core checked, and nothing it
//! could announce to or fetch from.

use bw_core::torrent::Metainfo;

/// `d4:info…12:piece layers…e`: the info dictionary as it was hashed, and
/// the layer of each v2 file larger than a piece, keyed by its root in
/// ascending order as bencode wants.
pub fn of(metainfo: &Metainfo) -> Vec<u8> {
    let mut layers: Vec<(&[u8; 32], &[u8])> = metainfo
        .files()
        .iter()
        .enumerate()
        .filter_map(|(index, file)| Some((file.pieces_root.as_ref()?, metainfo.piece_layer(index)?.as_ref())))
        .collect();
    layers.sort_by(|left, right| left.0.cmp(right.0));
    layers.dedup_by(|left, right| left.0 == right.0);
    let info = metainfo.info_bytes();
    let mut out = Vec::with_capacity(info.len() + 64);
    out.extend_from_slice(b"d4:info");
    out.extend_from_slice(info);
    if !layers.is_empty() {
        out.extend_from_slice(b"12:piece layersd");
        for (root, layer) in layers {
            out.extend_from_slice(b"32:");
            out.extend_from_slice(root);
            out.extend_from_slice(format!("{}:", layer.len()).as_bytes());
            out.extend_from_slice(layer);
        }
        out.push(b'e');
    }
    out.push(b'e');
    out
}
