//! The host side of every `bitwire:plugin` import, and the linker that
//! offers them with WASI. A component importing anything else does not
//! instantiate.

mod basic;
mod kv;
mod refused;

pub use kv::{MAX_KEY_BYTES, MAX_VALUE_BYTES};

use wasmtime::component::{HasSelf, Linker};

use super::bindings::bitwire::plugin::types::HostError;
use super::bindings::bitwire::plugin::{
    credentials, engine, exec, http, kv as kv_import, log, net, notifications, progress, types,
};
use super::state::HostState;
use crate::broker::{Denial, DenialKind};

/// The WIT error for a refusal, naming the capability.
fn denied(denial: Denial) -> HostError {
    let name = denial.capability.name().to_owned();
    match denial.kind {
        DenialKind::Denied => HostError::Denied(name),
        DenialKind::Unsupported => HostError::Unsupported(name),
    }
}

fn this(state: &mut HostState) -> &mut HostState {
    state
}

/// A linker with WASI and every `bitwire:plugin` import.
pub fn linker(engine: &wasmtime::Engine) -> wasmtime::Result<Linker<HostState>> {
    let mut linker = Linker::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    types::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    http::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    kv_import::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    credentials::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    exec::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    engine::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    net::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    progress::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    notifications::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    log::add_to_linker::<_, HasSelf<_>>(&mut linker, this)?;
    Ok(linker)
}
