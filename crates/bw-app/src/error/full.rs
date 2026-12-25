use std::fmt;

use bw_core::bounded::Label;

pub(super) fn data_folder_full(formatter: &mut fmt::Formatter<'_>, volume: Option<&Label>) -> fmt::Result {
    match volume {
        Some(volume) => write!(formatter, "{volume}, where Bitwire keeps its data, is full"),
        None => formatter.write_str("the disk where Bitwire keeps its data is full"),
    }
}
