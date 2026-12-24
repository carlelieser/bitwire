//! The torrent gate (ARCHITECTURE A-89, FEATURES F-2.10): until the part
//! store meets its contract, `job.add` refuses a call that holds a magnet
//! link or a `.torrent` file, naming every such input, so a front end
//! drops exactly those and sends the rest once. The store-contract PR
//! removes it.

use bw_core::api::{ErrorData, ErrorKind, RefusalDetail, RpcError};
use bw_core::locator::Locator;

/// Refuses the whole call when any input is a torrent, with the index of
/// each, rising. A link that serves a torrent is only known after its
/// probe, so it downloads as a plain file.
pub(super) fn check_torrents(inputs: &[Locator]) -> Result<(), RpcError> {
    let torrents: Vec<u64> = (0_u64..)
        .zip(inputs)
        .filter(|(_, input)| is_torrent(input))
        .map(|(index, _)| index)
        .collect();
    if torrents.is_empty() {
        return Ok(());
    }
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.detail = Some(RefusalDetail::TorrentsUnavailable);
    data.inputs = Some(torrents);
    Err(RpcError::with_data(
        data,
        "torrents are not available in this build",
    ))
}

fn is_torrent(input: &Locator) -> bool {
    match input {
        Locator::Magnet(_) => true,
        Locator::File(path) => path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent")),
        Locator::Url(_) => false,
    }
}
