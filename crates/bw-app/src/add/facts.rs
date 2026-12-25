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
