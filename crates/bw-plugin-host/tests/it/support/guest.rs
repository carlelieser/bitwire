//! Guest fixtures written as core-module text: the resolver world's dummy
//! module, whose imports and exports already have their lowered
//! signatures, with chosen function bodies spliced in. Memory: one page;
//! `RESULT` is the zeroed area an export returns, `SCRATCH` holds what
//! an import writes back, and data sits from `DATA` on.

use super::{dummy_text, encode_text};

const WORLD: &str = "resolver-plugin";
pub const RESULT: u32 = 1024;
pub const SCRATCH: u32 = 3000;
pub const DATA: u32 = 2048;

pub struct Guest {
    text: String,
    data: Vec<(u32, String)>,
    fields: Vec<String>,
}

impl Guest {
    /// Every export traps; `init` succeeds and allocation works.
    pub fn new() -> Self {
        let text = dummy_text(WORLD).replace("(memory (;0;) 0)", "(memory (;0;) 1)");
        let guest = Self {
            text,
            data: Vec::new(),
            fields: Vec::new(),
        };
        // realloc(old, old_size, align, size): the bump pointer rounded up
        // to `align`, then moved past `size`.
        let bump = "global.get $bump\n local.get 2\n i32.add\n i32.const 1\n i32.sub\n \
                    local.get 2\n i32.const 1\n i32.sub\n i32.const -1\n i32.xor\n i32.and\n \
                    global.set $bump\n global.get $bump\n \
                    global.get $bump\n local.get 3\n i32.add\n global.set $bump";
        guest
            .body("cm32p2_realloc", bump)
            .body("lifecycle@1.0.0-rc.1|init", &format!("i32.const {RESULT}"))
    }

    /// The export whose name ends in `export` runs `body` in place of what it ran.
    pub fn body(mut self, export: &str, body: &str) -> Self {
        let index = self.export_index(export);
        let header = format!("(func (;{index};) ");
        let start = self.text.find(&header).expect("export's function is defined");
        let first = start + self.text[start..].find('\n').expect("signature line") + 1;
        let close = start + self.text[start..].find("\n  )").expect("body closes");
        self.text.replace_range(first..close, body);
        self
    }

    /// `bytes` placed at `at`.
    pub fn data(mut self, at: u32, bytes: &str) -> Self {
        self.data.push((at, bytes.to_owned()));
        self
    }

    /// `field` (a table, a memory, a function) added to the module.
    pub fn field(mut self, field: &str) -> Self {
        self.fields.push(field.to_owned());
        self
    }

    /// The function index of the import `name` of `interface`.
    pub fn import(&self, interface: &str, name: &str) -> u32 {
        let pattern = format!("{interface}@");
        let line = self
            .text
            .lines()
            .find(|line| {
                line.contains("(import")
                    && line.contains(&pattern)
                    && line.contains(&format!("\" \"{name}\""))
            })
            .unwrap_or_else(|| panic!("no import {interface}.{name}"));
        index_in(line, "(func (;")
    }

    fn export_index(&self, export: &str) -> u32 {
        let line = self
            .text
            .lines()
            .find(|line| line.contains("(export") && line.contains(&format!("{export}\"")))
            .unwrap_or_else(|| panic!("no export {export}"));
        index_in(line, "(func ")
    }

    pub fn build(self) -> Vec<u8> {
        let mut text = self.text;
        let end = text.rfind(')').expect("module closes");
        let mut fields = format!("(global $bump (mut i32) (i32.const {}))\n", 8192);
        for (at, bytes) in &self.data {
            fields.push_str(&format!("(data (i32.const {at}) \"{bytes}\")\n"));
        }
        for field in &self.fields {
            fields.push_str(field);
            fields.push('\n');
        }
        text.insert_str(end, &fields);
        encode_text(WORLD, &text)
    }
}

fn index_in(line: &str, marker: &str) -> u32 {
    let start = line.find(marker).expect("index marker") + marker.len();
    let digits: String = line[start..]
        .chars()
        .filter(|c| *c != ';')
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().expect("function index")
}

/// A body that stores `value` as a byte at `at`.
pub fn byte(at: u32, value: u32) -> String {
    format!("i32.const {at}\n i32.const {value}\n i32.store8\n")
}

/// A body that stores `value` as a 32-bit word at `at`.
pub fn word(at: u32, value: u32) -> String {
    format!("i32.const {at}\n i32.const {value}\n i32.store\n")
}
