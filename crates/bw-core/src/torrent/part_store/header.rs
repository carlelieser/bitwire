//! The part store's header (ARCHITECTURE §6.3), little-endian throughout:
//! the mark `BWPS`, the version as a u16, the count of named slots as a
//! u32, then one u32 piece index per named slot, in slot order.

use super::{DamagedHeader, PartStoreLayout};

const MARK: [u8; 4] = *b"BWPS";
const VERSION: u16 = 1;
/// The mark, the version, and the count.
pub(super) const HEADER_PREFIX: u64 = 10;
/// Where the count sits.
pub(super) const COUNT_AT: u64 = 6;
/// The bytes of one entry.
pub(super) const HEADER_ENTRY: u64 = 4;

/// The pieces `head`, the store's first `min(size, room)` bytes, names,
/// slot by slot, in a store of `size` bytes; `None` when it holds fewer
/// bytes than the prefix, as a store whose creation was cut short. The
/// store must hold `10 + 4 × count` bytes by its size, whatever `head`
/// holds past them. Bytes past the counted entries are an entry not yet
/// counted, and are not read.
pub(super) fn parse(
    layout: &PartStoreLayout,
    head: &[u8],
    size: u64,
) -> Result<Option<Vec<u64>>, DamagedHeader> {
    if size < HEADER_PREFIX {
        return Ok(None);
    }
    let prefix = head.get(..HEADER_PREFIX as usize).ok_or(DamagedHeader::Length)?;
    if prefix[..4] != MARK {
        return Err(DamagedHeader::Unmarked);
    }
    let version = u16::from_le_bytes([prefix[4], prefix[5]]);
    if version != VERSION {
        return Err(DamagedHeader::Version(version));
    }
    let count = u64::from(read_u32(&prefix[6..]));
    let end = HEADER_PREFIX + HEADER_ENTRY * count;
    if end > layout.header_len() || end > size {
        return Err(DamagedHeader::Length);
    }
    let entries = head
        .get(HEADER_PREFIX as usize..end as usize)
        .ok_or(DamagedHeader::Length)?;
    let pieces = entries.chunks_exact(HEADER_ENTRY as usize).map(read_u32);
    Ok(Some(pieces.map(u64::from).collect()))
}

/// The header that names `pieces`, slot by slot.
pub(super) fn write(pieces: &[u64]) -> Vec<u8> {
    let entries = pieces.iter().flat_map(|piece| entry(*piece));
    let count = u32::try_from(pieces.len()).expect("fewer slots than files");
    MARK.into_iter()
        .chain(VERSION.to_le_bytes())
        .chain(count.to_le_bytes())
        .chain(entries)
        .collect()
}

/// The entry naming piece `piece`.
pub(super) fn entry(piece: u64) -> [u8; 4] {
    u32::try_from(piece)
        .expect("fewer pieces than u32::MAX")
        .to_le_bytes()
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().expect("four bytes"))
}
