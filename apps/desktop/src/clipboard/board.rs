//! The system clipboard as the monitor sees it: a change count to look at
//! often, and text to read only when that moves.

use async_trait::async_trait;
use serde::Serialize;

use super::guard::Copied;

/// Whether Bitwire may look at the clipboard.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Allowed,
    /// The system refuses every look (macOS, *always deny*).
    Blocked,
    /// The system shows the clipboard to a focused window only (Wayland
    /// without a data-control protocol).
    FocusedOnly,
}

#[async_trait]
pub trait Board: Send + Sync {
    /// Whether the monitor is on: a system that has to be watched for
    /// changes is watched only then.
    fn watch(&self, _is_on: bool) {}

    /// Fails with the reason when the system can't be asked.
    async fn access(&self) -> Result<Access, String>;

    /// A number the system moves whenever the clipboard changes. Looking at
    /// it reads nothing.
    async fn change_count(&self) -> Result<u64, String>;

    /// The copied text, unless it is marked private or too long; neither is
    /// read. Fails with the reason when the clipboard can't be read.
    async fn read(&self) -> Result<Copied, String>;
}
