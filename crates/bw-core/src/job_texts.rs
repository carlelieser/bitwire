//! The texts a server or the system gives a job, bounded as they are
//! stored (ARCHITECTURE §9.2): each is cut at a character to its bound and
//! the cut recorded in the job's `truncated`, so nothing stored is past it.

use crate::ports::JobRecord;
use crate::text_bounds::{JobText, cut_owned};

/// Those texts as a job held them before a change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GivenTexts {
    error_message: Option<String>,
    mime: Option<String>,
    volume: Option<String>,
    origin: Option<String>,
}

impl GivenTexts {
    pub fn of(job: &JobRecord) -> Self {
        Self {
            error_message: job.error_message.clone(),
            mime: job.mime.clone(),
            volume: job.disk_full.as_ref().map(|full| full.volume.clone()),
            origin: job
                .error_challenge
                .as_ref()
                .map(|challenge| challenge.origin.clone()),
        }
    }

    /// Bounds the texts of `job` after a change: a text the change replaced
    /// loses an earlier cut's record, and one past its bound is cut and
    /// recorded.
    pub fn bound(&self, job: &mut JobRecord) {
        let now = Self::of(job);
        let mut truncated = std::mem::take(&mut job.truncated);
        for (text, was, is) in [
            (JobText::ErrorMessage, &self.error_message, &now.error_message),
            (JobText::Mime, &self.mime, &now.mime),
            (JobText::DiskFullVolume, &self.volume, &now.volume),
            (JobText::Origin, &self.origin, &now.origin),
        ] {
            if was != is || is.is_none() {
                truncated.retain(|cut| *cut != text);
            }
        }
        for (text, value) in texts_of(job) {
            let (kept, is_cut) = cut_owned(text, std::mem::take(value));
            *value = kept;
            if is_cut && !truncated.contains(&text) {
                truncated.push(text);
            }
        }
        job.truncated = truncated;
    }
}

/// Each text of `job` a server or the system gave, to bound in place.
fn texts_of(job: &mut JobRecord) -> Vec<(JobText, &mut String)> {
    let message = job
        .error_message
        .as_mut()
        .map(|text| (JobText::ErrorMessage, text));
    let mime = job.mime.as_mut().map(|text| (JobText::Mime, text));
    let volume = job
        .disk_full
        .as_mut()
        .map(|full| (JobText::DiskFullVolume, &mut full.volume));
    let origin = job
        .error_challenge
        .as_mut()
        .map(|challenge| (JobText::Origin, &mut challenge.origin));
    [message, mime, volume, origin].into_iter().flatten().collect()
}
