//! How much code `plugin.wasm` holds, read before it is validated or
//! compiled: compiling costs time and memory in proportion to the code,
//! so a component past any of these limits is refused at once (PLUGINS
//! §3, §8.1). The limits sit at a clear multiple of what a real
//! toolchain's resolver needs (`fixtures/resolver`, PLUGINS §8.1).

use wasmparser::{BinaryReaderError, FunctionBody, Parser, Payload};

use super::error::{PackageError, PackageErrorKind};

/// Functions defined across every core module of the component.
pub const MAX_FUNCTIONS: u32 = 20_000;
/// Bytes of the largest function body.
pub const MAX_FUNCTION_BYTES: u64 = 1 << 20;
/// Locals one function declares.
pub const MAX_LOCALS: u32 = 10_000;
/// Bytes of code across every core module of the component.
pub const MAX_CODE_BYTES: u64 = 16 << 20;

/// What the component's code sections hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodeSize {
    pub functions: u32,
    pub largest_function: u64,
    pub most_locals: u32,
    pub code_bytes: u64,
}

impl CodeSize {
    /// Reads every code section of `wasm`, nested core modules included.
    pub fn of(wasm: &[u8]) -> Result<Self, BinaryReaderError> {
        let mut size = Self::default();
        for payload in Parser::new(0).parse_all(wasm) {
            match payload? {
                Payload::CodeSectionStart {
                    count, size: bytes, ..
                } => {
                    size.functions = size.functions.saturating_add(count);
                    size.code_bytes = size.code_bytes.saturating_add(u64::from(bytes));
                }
                Payload::CodeSectionEntry(body) => size.count(&body)?,
                _ => {}
            }
        }
        Ok(size)
    }

    fn count(&mut self, body: &FunctionBody<'_>) -> Result<(), BinaryReaderError> {
        let range = body.range();
        self.largest_function = self.largest_function.max(range.end - range.start);
        let mut locals = 0_u32;
        for declared in body.get_locals_reader()? {
            locals = locals.saturating_add(declared?.0);
        }
        self.most_locals = self.most_locals.max(locals);
        Ok(())
    }

    /// Refuses code past any limit, naming the first it passes.
    pub fn check(&self) -> Result<(), PackageError> {
        let passed = [
            (u64::from(self.functions), u64::from(MAX_FUNCTIONS), "functions"),
            (self.largest_function, MAX_FUNCTION_BYTES, "bytes in one function"),
            (
                u64::from(self.most_locals),
                u64::from(MAX_LOCALS),
                "locals in one function",
            ),
            (self.code_bytes, MAX_CODE_BYTES, "bytes of code"),
        ];
        let Some((found, limit, what)) = passed.into_iter().find(|(found, limit, _)| found > limit) else {
            return Ok(());
        };
        let reason = format!("plugin.wasm has {found} {what}, past the limit of {limit}");
        Err(PackageError::new(PackageErrorKind::CodeTooLarge, reason))
    }
}
