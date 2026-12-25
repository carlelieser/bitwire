use std::fmt;
use std::str::FromStr;

pub const MAX_ID_BYTES: usize = 128;
const MAX_LABEL_BYTES: usize = 63;
const RESERVED: &str = "bitwire";

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginIdError {
    pub input: String,
}

impl fmt::Display for PluginIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid plugin id {:?}: expected reverse-DNS labels such as dev.example.name",
            self.input
        )
    }
}

impl std::error::Error for PluginIdError {}

impl PluginId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_reserved(&self) -> bool {
        self.0.split('.').next() == Some(RESERVED)
    }
}

impl FromStr for PluginId {
    type Err = PluginIdError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let labels: Vec<&str> = input.split('.').collect();
        let is_sized = input.len() <= MAX_ID_BYTES && labels.len() >= 2;
        if is_sized && labels.iter().all(|label| is_label(label)) {
            return Ok(Self(input.to_owned()));
        }
        Err(PluginIdError {
            input: input.chars().take(MAX_ID_BYTES).collect(),
        })
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn is_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let (Some(first), Some(last)) = (bytes.first(), bytes.last()) else {
        return false;
    };
    let is_edge_alphanumeric = is_lower_alphanumeric(*first) && is_lower_alphanumeric(*last);
    let is_body_valid = bytes
        .iter()
        .all(|byte| is_lower_alphanumeric(*byte) || *byte == b'-');
    is_edge_alphanumeric && is_body_valid && bytes.len() <= MAX_LABEL_BYTES
}

fn is_lower_alphanumeric(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}
