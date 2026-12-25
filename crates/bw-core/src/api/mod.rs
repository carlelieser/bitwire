//! The client interface's wire format (ARCHITECTURE §9.2): JSON-RPC 2.0
//! messages in 4-byte big-endian length frames. Pure types and codecs; the
//! transports live in `bw-rpc` and `bw-rpc-client`.

pub mod add;
pub mod commands;
pub mod counts;
pub mod diagnostics;
pub mod duplicates;
pub mod engine;
mod envelope;
mod error;
mod error_field;
mod refused_rule;
pub mod events;
mod frame;
pub mod fs;
mod hello;
pub mod history;
pub mod job;
pub mod listing;
pub mod names;
pub mod plugin;
pub mod plugin_values;
pub mod proxy;
pub mod queue;
mod refusal_detail;
pub mod remove;
pub mod request;
pub mod select;
pub mod settings;

pub use envelope::{Id, Request, Response, RpcError};
pub use error::{ConnectionLimit, ErrorCause, ErrorData, ErrorKind, InternalReason, SizeExceeded};
pub use error_field::ErrorField;
pub use refused_rule::RefusedRule;
pub use frame::{FrameError, MAX_FRAME_LEN, frame_header, frame_len};
pub use hello::{
    API_VERSION, ClientInfo, HelloParams, HelloResult, MAX_HELLO_METHODS, SUPPORTED_VERSIONS, Scope,
    select_version,
};
pub use refusal_detail::RefusalDetail;
