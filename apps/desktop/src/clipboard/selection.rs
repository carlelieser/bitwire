//! A request to an X11 selection's owner for its content as one format, and
//! which reply answers it: a late reply to an earlier request, as one that
//! timed out, is for another format.

/// Bitwire's window asked for the selection as `target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub requestor: u32,
    pub target: u32,
}

impl Asked {
    /// Whether a `SelectionNotify` for `requestor` and `target` is the reply.
    pub fn is_answered_by(&self, requestor: u32, target: u32) -> bool {
        self.requestor == requestor && self.target == target
    }
}
