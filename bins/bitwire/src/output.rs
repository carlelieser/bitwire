//! How a command writes its result: as JSON or as text, and the layout of
//! a text table.

use crate::table::Layout;

#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub is_json: bool,
    pub layout: Layout,
}
