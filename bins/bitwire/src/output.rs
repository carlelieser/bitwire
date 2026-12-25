//! How a command writes its result: as JSON or as text, and the layout of
//! a text table.

use crate::connect::Connect;
use crate::table::Layout;

#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub is_json: bool,
    pub layout: Layout,
}

/// What a command runs with: how it prints, and where it connects.
pub struct Ctx<'a, C> {
    pub output: Output,
    pub connector: &'a C,
}

impl<'a, C: Connect> Ctx<'a, C> {
    pub fn new(output: Output, connector: &'a C) -> Self {
        Self { output, connector }
    }
}
