//! The system clipboard as the monitor sees it: a change count to look at
//! often, and text to read only when that moves.

use async_trait::async_trait;
use serde::Serialize;

use super::guard::Copied;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Allowed,
    /// macOS, *always deny*.
    Blocked,
    /// Wayland without a data-control protocol.
    FocusedOnly,
}

#[async_trait]
pub trait Board: Send + Sync {
    /// A system that has to be watched for changes is watched only while the monitor is on.
    fn watch(&self, _is_on: bool) {}

    async fn access(&self) -> Result<Access, String>;

    /// Looking at it reads nothing.
    async fn change_count(&self) -> Result<u64, String>;

    /// Text marked private or too long is not read.
    async fn read(&self) -> Result<Copied, String>;
}
