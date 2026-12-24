//! What a row's probe found, sent with the row as advice the rules are
//! judged on (FEATURES F-3.6 "Facts at the add").

/// A row's facts, each as `job.probe` gave it; `None` when not sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub mime: Option<String>,
    pub size: Option<u64>,
    pub suggested_name: Option<String>,
}

impl Facts {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
