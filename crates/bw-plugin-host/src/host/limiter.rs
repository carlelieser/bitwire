//! A growth past a limit traps the guest at once and is remembered, so the
//! fault names the limit.

use wasmtime::ResourceLimiter;

/// A component built by the SDKs needs a handful of each.
const MAX_INSTANCES: usize = 64;
const MAX_TABLES: usize = 64;
const MAX_MEMORIES: usize = 16;
const MAX_TABLE_ELEMENTS: usize = 1 << 20;
/// A function reference is a pointer in Wasmtime 51, the widest element
/// this host's features allow.
pub const TABLE_ELEMENT_BYTES: usize = size_of::<usize>();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind {
    Memory,
    Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitExceeded(pub LimitKind);

impl std::fmt::Display for LimitExceeded {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            LimitKind::Memory => formatter.write_str("the plugin's memory limit was reached"),
            LimitKind::Table => formatter.write_str("the plugin's table limit was reached"),
        }
    }
}

impl std::error::Error for LimitExceeded {}

/// Linear memory and tables of one store share one budget of bytes.
#[derive(Debug)]
pub struct Limiter {
    budget: usize,
    memories: usize,
    tables: usize,
    hit: Option<LimitKind>,
}

impl Limiter {
    pub fn new(memory: u64) -> Self {
        Self {
            budget: usize::try_from(memory).unwrap_or(usize::MAX),
            memories: 0,
            tables: 0,
            hit: None,
        }
    }

    /// Memory never shrinks, so this is also the most it held.
    pub fn used(&self) -> u64 {
        u64::try_from(self.memories).unwrap_or(u64::MAX)
    }

    pub fn hit(&self) -> Option<LimitKind> {
        self.hit
    }

    fn refuse(&mut self, kind: LimitKind) -> wasmtime::Result<bool> {
        self.hit = Some(kind);
        Err(wasmtime::Error::new(LimitExceeded(kind)))
    }
}

impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let grown = self.memories.saturating_sub(current).saturating_add(desired);
        if grown.saturating_add(self.tables) > self.budget {
            return self.refuse(LimitKind::Memory);
        }
        self.memories = grown;
        Ok(true)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if desired > MAX_TABLE_ELEMENTS {
            return self.refuse(LimitKind::Table);
        }
        let added = desired
            .saturating_sub(current)
            .saturating_mul(TABLE_ELEMENT_BYTES);
        let grown = self.tables.saturating_add(added);
        if grown.saturating_add(self.memories) > self.budget {
            return self.refuse(LimitKind::Memory);
        }
        self.tables = grown;
        Ok(true)
    }

    fn instances(&self) -> usize {
        MAX_INSTANCES
    }

    fn tables(&self) -> usize {
        MAX_TABLES
    }

    fn memories(&self) -> usize {
        MAX_MEMORIES
    }
}
