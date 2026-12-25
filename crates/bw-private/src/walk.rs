//! The shared walk: the links and folders on a path, checked
//! before anything is made under it and again once the folder is there.

use std::path::{Path, PathBuf};

use crate::{Maker, Owner, Refusal, Verdict, decide};

/// First half, before anything is made: so nothing is made under a link or
/// folder others could change.
pub(crate) fn walk_before(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    refuse_foreign_links_above(maker, path)?;
    if let Some(above) = path.ancestors().skip(1).find(|above| above.is_dir()) {
        is_safe_from(maker, above)?;
    }
    Ok(())
}

/// Second half, once the folder is there. The links above are checked again
/// as one may have been planted at a folder made meanwhile. Returns the
/// resolved path and the verdict.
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

/// A link owned by anyone else could be re-pointed by them.
fn refuse_foreign_links_above(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    for (depth, above) in path.ancestors().enumerate().skip(1) {
        if !maker.is_trusted_link(above).map_err(Refusal::NotPrivate)? {
            let link = above.to_path_buf();
            return Err(Refusal::ForeignLinkAbove { link, depth });
        }
    }
    Ok(())
}

fn refuse_foreign_link(maker: &impl Maker, path: &Path) -> Result<(), Refusal> {
    match maker.link_owner(path).map_err(Refusal::NotPrivate)? {
        None | Some(Owner::User) => Ok(()),
        Some(Owner::Other) => Err(Refusal::ForeignOwner),
        Some(Owner::Missing) => Err(Refusal::NotKept),
    }
}

/// `folder` is resolved first.
pub(crate) fn is_safe_from(maker: &impl Maker, folder: &Path) -> Result<(), Refusal> {
    let folder = std::fs::canonicalize(folder).map_err(Refusal::NotPrivate)?;
    if maker.is_safe_from(&folder).map_err(Refusal::NotPrivate)? {
        Ok(())
    } else {
        Err(Refusal::OthersCanChange)
    }
}
