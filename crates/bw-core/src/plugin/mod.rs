//! Plugin vocabulary shared by the host, the store, and the API
//! (PLUGINS.md): ids, extension kinds and names, capabilities, and the
//! values an add sends for plugins.

mod capability;
mod change;
mod extension;
mod id;
mod values;

pub use capability::{Capability, Risk};
pub use change::PluginChange;
pub use extension::{ExtensionKind, ExtensionName, ExtensionNameError, MAX_EXTENSION_NAME_BYTES};
pub use id::{MAX_ID_BYTES, PluginId, PluginIdError};
pub use values::{FieldPairs, PluginValues, is_extension_key};
