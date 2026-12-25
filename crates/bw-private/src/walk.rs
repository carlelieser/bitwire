//! The shared walk (A-160): the links and folders on a path, checked
//! before anything is made under it and again once the folder is there.

use std::path::{Path, PathBuf};

use crate::{Maker, Owner, Refusal, Verdict, decide};

/// The shared walk's first half, before anything is made or used (A-160):
/// no link of another user's above `path`, and the folders already above
/// it closed to others, so nothing is made under one others could change.
pub(crate) fn walk_before(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    refuse_foreign_links_above(maker, path)?;
    if let Some(above) = path.ancestors().skip(1).find(|above| above.is_dir()) {
        is_safe_from(maker, above)?;
    }
    Ok(())
}

/// The shared walk's second half, once the folder is there: the links above
/// again (one may have been planted at a folder made meanwhile), the link
/// `path` ends in, then the resolved folder, the folder above it, and what
/// the folder reads as. Its resolved path, and the verdict on it.
pub(crate) fn walk_after<M: Maker>(
    maker: &M,
    path: &Path,
    protection: &M::Protection,
) -> Result<(PathBuf, Verdict), Refusal> {
    refuse_foreign_links_above(maker, path)?;
    refuse_foreign_link(maker, path)?;
    let path = std::fs::canonicalize(path).map_err(Refusal::NotPrivate)?;
    if let Some(above) = path.parent() {
        is_safe_from(maker, above)?;
    }
    let found = maker.folder(&path, protection).map_err(Refusal::NotPrivate)?;
    Ok((path, decide(found)))
}

/// Refused, naming the link, when a link on `path`, above its last part,
/// is neither the user's nor the system's: its owner could re-point it.
fn refuse_foreign_links_above(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    for (depth, above) in path.ancestors().enumerate().skip(1) {
        if !maker.is_trusted_link(above).map_err(Refusal::NotPrivate)? {
            let link = above.to_path_buf();
            return Err(Refusal::ForeignLinkAbove { link, depth });
        }
    }
    Ok(())
}

/// Refused when `path` ends in a link of another user's, or in one with no
/// owner; any other link, or none, passes.
fn refuse_foreign_link(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    match maker.link_owner(path).map_err(Refusal::NotPrivate)? {
        None | Some(Owner::User) => Ok(()),
        Some(Owner::Other) => Err(Refusal::ForeignOwner),
        Some(Owner::Missing) => Err(Refusal::NotKept),
    }
}

/// Refused when `folder`, or a folder above it, lets others replace what
/// it holds; `folder` is resolved first, as the folder is.
pub(crate) fn is_safe_from(maker: &impl Maker, folder: &Path) -> Result<(), Refusal> {
    let folder = std::fs::canonicalize(folder).map_err(Refusal::NotPrivate)?;
    if maker.is_safe_from(&folder).map_err(Refusal::NotPrivate)? {
        Ok(())
    } else {
        Err(Refusal::OthersCanChange)
    }
}
