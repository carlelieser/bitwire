//! How much code `plugin.wasm` holds, read before it is validated or
//! compiled: compiling costs time and memory in proportion to the code,
//! so a component past any of these limits is refused at once (PLUGINS
//! §3). The limits sit at a clear multiple of what a real toolchain's
//! resolver needs (`fixtures/resolver`).

use wasmparser::{
    BinaryReaderError, CanonicalFunction, ComponentCanonicalSectionReader, FunctionBody, ImportSectionReader,
    Parser, Payload,
};

use super::error::{PackageError, PackageErrorKind};

/// Functions Wasmtime compiles for the component: every core function
/// body and core import, and each canonical function, a `canon lower`
/// counted [`LOWER_WEIGHT`] times.
pub const MAX_FUNCTIONS: u32 = 15_000;
/// What one `canon lower` counts toward [`MAX_FUNCTIONS`]: Wasmtime
/// compiles two trampolines for it, and it can need a fused adapter.
pub const LOWER_WEIGHT: u32 = 3;
/// Bytes of the largest function body.
pub const MAX_FUNCTION_BYTES: u64 = 1 << 20;
/// Locals one function declares.
pub const MAX_LOCALS: u32 = 10_000;
/// Locals declared across every function of every core module: Cranelift
/// zero-initialises each, so the per-function limit alone would let the
/// cost grow with the function count.
pub const MAX_TOTAL_LOCALS: u64 = 1_000_000;
/// Bytes of code across every core module of the component.
pub const MAX_CODE_BYTES: u64 = 16 << 20;

/// How much code the component holds for Wasmtime to compile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodeSize {
    pub functions: u32,
    pub largest_function: u64,
    pub most_locals: u32,
    pub total_locals: u64,
    pub code_bytes: u64,
}

impl CodeSize {
    /// Reads every code, core import and canonical section of `wasm`,
    /// nested components and core modules included.
    pub fn of(wasm: &[u8]) -> Result<Self, BinaryReaderError> {
        let mut size = Self::default();
        for payload in Parser::new(0).parse_all(wasm) {
            match payload? {
                Payload::CodeSectionStart {
                    count, size: bytes, ..
                } => {
                    size.add_functions(count);
                    size.code_bytes = size.code_bytes.saturating_add(u64::from(bytes));
                }
                Payload::CodeSectionEntry(body) => size.count(&body)?,
                Payload::ImportSection(imports) => size.count_imports(imports)?,
                Payload::ComponentCanonicalSection(canonicals) => size.count_canonicals(canonicals)?,
                _ => {}
            }
        }
        Ok(size)
    }

    fn add_functions(&mut self, count: u32) {
        self.functions = self.functions.saturating_add(count);
    }

    fn count_imports(&mut self, imports: ImportSectionReader<'_>) -> Result<(), BinaryReaderError> {
        for import in imports.into_imports() {
            import?;
            self.add_functions(1);
        }
        Ok(())
    }

    fn count_canonicals(
        &mut self,
        canonicals: ComponentCanonicalSectionReader<'_>,
    ) -> Result<(), BinaryReaderError> {
        for canonical in canonicals {
            let weight = match canonical? {
                CanonicalFunction::Lower { .. } => LOWER_WEIGHT,
                _ => 1,
            };
            self.add_functions(weight);
        }
        Ok(())
    }

    fn count(&mut self, body: &FunctionBody<'_>) -> Result<(), BinaryReaderError> {
        let range = body.range();
        self.largest_function = self.largest_function.max(range.end - range.start);
        let mut locals = 0_u32;
        for declared in body.get_locals_reader()? {
            locals = locals.saturating_add(declared?.0);
        }
        self.most_locals = self.most_locals.max(locals);
        self.total_locals = self.total_locals.saturating_add(u64::from(locals));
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
            (self.total_locals, MAX_TOTAL_LOCALS, "locals in all"),
            (self.code_bytes, MAX_CODE_BYTES, "bytes of code"),
        ];
        let Some((found, limit, what)) = passed.into_iter().find(|(found, limit, _)| found > limit) else {
            return Ok(());
        };
        let reason = format!("plugin.wasm has {found} {what}, past the limit of {limit}");
        Err(PackageError::new(PackageErrorKind::CodeTooLarge, reason))
    }
}
