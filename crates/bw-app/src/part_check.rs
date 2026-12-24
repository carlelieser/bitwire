//! A resumed job trusts what its stored coverage says is on disk only as
//! far as its part reaches: a part that is missing, or shorter than the
//! coverage claims, starts the download over, so no file is finished with
//! ranges it never received (ARCHITECTURE §7.3).

use bw_core::path::TargetPath;
use bw_core::segment::SegmentMap;

use crate::actor::Halt;
use crate::halt::storage_halt;
use crate::plan::too_large;
use crate::progress::Coverage;
use crate::transfer::Attempt;

impl Attempt<'_> {
    /// `coverage`, or none of it when the part of `target` does not hold
    /// every byte it claims.
    pub(crate) async fn trusted(
        &self,
        coverage: Coverage,
        target: &TargetPath,
        size: Option<u64>,
    ) -> Result<Coverage, Halt> {
        if self.has_part_of(target, coverage.claimed_end()).await? {
            return Ok(coverage);
        }
        match size {
            Some(size) => Ok(Coverage::Blocks(
                SegmentMap::new(size).map_err(|error| too_large(&error))?,
            )),
            None => Ok(Coverage::Prefix(0)),
        }
    }

    /// Whether the part of `target` is at least `claimed` bytes long; with
    /// nothing claimed, it need not exist.
    pub(crate) async fn has_part_of(&self, target: &TargetPath, claimed: u64) -> Result<bool, Halt> {
        if claimed == 0 {
            return Ok(true);
        }
        let storage = &self.shared.storage;
        let size = storage.part_size(target).await.map_err(storage_halt)?;
        Ok(size.is_some_and(|size| size >= claimed))
    }
}
