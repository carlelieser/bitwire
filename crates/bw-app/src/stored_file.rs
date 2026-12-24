//! Whether a probe confirms the file a job stored before, so its bytes
//! can be kept.

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, Probe, ResourceRecord, Retry};

use crate::actor::Halt;

/// Whether the probe confirms the stored file: a validator on both sides
/// that matches, and the same size.
pub(crate) fn is_unchanged(stored: &ResourceRecord, probe: &Probe) -> bool {
    stored.validator.is_some() && stored.validator == probe.validator && stored.size == probe.size
}

/// The failure for a stored file the probe does not confirm.
pub(crate) fn remote_changed(stored: &ResourceRecord, probe: &Probe) -> Halt {
    let is_different = stored.size != probe.size
        || matches!(
            (&stored.validator, &probe.validator),
            (Some(saved), Some(current)) if saved != current
        );
    let reason = if is_different {
        "the file changed on the server"
    } else {
        "the file cannot be verified against the server"
    };
    Halt::from(AdapterFailure::new(
        JobErrorKind::RemoteChanged,
        Retry::Fatal,
        reason,
    ))
}
