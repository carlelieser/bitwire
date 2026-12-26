//! The verdict a download ends in: `Saved ./big.iso (4.4 GiB in 3m 12s,
//! sha256 verified)`, or the download's own failure, a checksum that did
//! not matching exiting 4.

use std::path::Path;

use bw_core::api::job::{ChecksumStatus, ChecksumView, JobErrorView, JobState, JobView};

use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::home::Home;
use crate::units;

use super::line;

/// The job error kind of a file whose checksum did not match.
const CHECKSUM_MISMATCH: &str = "checksum_mismatch";

/// Where the saved line points: `-o` as the person gave it, or the job's
/// folder written with this machine's home.
pub struct Place<'a> {
    given: Option<&'a Path>,
    home: &'a Home,
}

impl<'a> Place<'a> {
    #[must_use]
    pub fn new(given: Option<&'a Path>, home: &'a Home) -> Self {
        Self { given, home }
    }

    /// The command as the job ended: `current` is the state the watch saw
    /// it reach, the verdict's own; the view gives its sizes and its path.
    pub fn verdict(&self, current: JobState, view: &JobView, error: Option<&JobErrorView>) -> Printed {
        match current {
            JobState::Complete => self.saved(view),
            _ => Printed::from(String::new()).ended_by(self.failed(error)),
        }
    }

    /// `Saved ./big.iso (4.4 GiB in 3m 12s, sha256 verified)`; a size or a
    /// checksum that is not there is left out.
    fn saved(&self, view: &JobView) -> Printed {
        let size = view
            .total_bytes
            .map_or_else(String::new, |total| format!("{} ", units::iec(total)));
        let mut parts = vec![format!("{size}in {}", line::elapsed(view.elapsed_seconds))];
        parts.extend(view.checksums.iter().filter_map(verified));
        Printed::from(format!("Saved {} ({})", self.path_of(view), parts.join(", ")))
    }

    /// Where the file is: `-o` as it was given, or the job's folder and name.
    fn path_of(&self, view: &JobView) -> String {
        if let Some(given) = self.given {
            return given.display().to_string();
        }
        match &view.directory {
            Some(directory) => Path::new(&self.home.shown(directory))
                .join(&view.name)
                .display()
                .to_string(),
            None => view.name.clone(),
        }
    }

    /// A failed download's own error as the command's failure.
    fn failed(&self, error: Option<&JobErrorView>) -> Failure {
        let Some(error) = error else {
            return Failure::new(exit::FAILURE, "the download failed");
        };
        if error.kind == CHECKSUM_MISMATCH {
            let message = error
                .message
                .as_deref()
                .unwrap_or("the file's checksum did not match");
            return Failure::new(exit::CHECKSUM, message);
        }
        let message = error
            .message
            .clone()
            .unwrap_or_else(|| format!("the download failed ({})", error.kind));
        Failure::new(exit::FAILURE, message)
    }
}

/// A checksum that matched, as its word in the saved line.
fn verified(checksum: &ChecksumView) -> Option<String> {
    (checksum.status == ChecksumStatus::Verified).then(|| format!("{} verified", checksum.algorithm))
}
