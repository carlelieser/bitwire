//! A late reply to an earlier X11 selection request, such as one that timed
//! out, is for another format and must not answer the current one.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub requestor: u32,
    pub target: u32,
}

impl Asked {
    pub fn is_answered_by(&self, requestor: u32, target: u32) -> bool {
        self.requestor == requestor && self.target == target
    }
}
