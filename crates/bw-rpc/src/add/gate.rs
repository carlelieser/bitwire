//! The torrent gate (ARCHITECTURE A-89, FEATURES F-2.10): until the part
//! store meets its contract, `job.add` refuses a call that holds a magnet
//! link or a `.torrent` file, naming every such input, so a front end
//! drops exactly those and sends the rest once. The store-contract PR
//! removes it.

use bw_app::NewJob;
use bw_core::api::add::AddInput;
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

/// Refuses a private download of a torrent (A11) at the `private` that
/// asked for it, the entry's own or the shared one, while no private
/// torrent rule (stop at data complete, never seed) exists. It stands
/// apart from the torrent gate above and outlives it.
pub(super) fn check_private_torrent(index: usize, input: &AddInput, new: &NewJob) -> Result<(), RpcError> {
    if !new.is_private_download || !is_torrent(&new.job.input) {
        return Ok(());
    }
    let has_own = input.own_options().is_some_and(|own| own.private.is_some());
    let path = if has_own {
        format!("inputs[{index}].options.private")
    } else {
        "options.private".to_owned()
    };
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.path = Some(path);
    Err(RpcError::with_data(
        data,
        "a torrent cannot be a private download in this build",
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
