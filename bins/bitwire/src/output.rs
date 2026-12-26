use crate::connect::Connect;
use crate::table::Layout;

#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub is_json: bool,
    /// `-q` prints errors only, progress lines and documents alike.
    pub is_quiet: bool,
    pub layout: Layout,
}

pub struct Ctx<'a, C> {
    pub output: Output,
    pub connector: &'a C,
}

impl<'a, C: Connect> Ctx<'a, C> {
    pub fn new(output: Output, connector: &'a C) -> Self {
        Self { output, connector }
    }
}
