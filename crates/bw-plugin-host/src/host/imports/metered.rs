//! The imports that do host work, `log` and `kv`, linked through wrappers
//! that hold the store: each takes what its call charged off the store's
//! fuel before the guest runs again (PLUGINS §3.2, A-78).

use wasmtime::StoreContextMut;
use wasmtime::component::Linker;

use super::super::bindings::bitwire::plugin::kv::Host as Kv;
use super::super::bindings::bitwire::plugin::log::{Host as Log, Level};
use super::super::call::take_host_work;
use super::super::state::HostState;
use crate::wit::{API_VERSION, PACKAGE};

type Store<'a> = StoreContextMut<'a, HostState>;

/// `answer`, once the host work charged for it is taken.
fn taken<R>(store: &mut Store<'_>, answer: wasmtime::Result<R>) -> wasmtime::Result<(R,)> {
    let answer = answer?;
    take_host_work(store)?;
    Ok((answer,))
}

fn interface(name: &str) -> String {
    format!("{PACKAGE}/{name}@{API_VERSION}")
}

/// Adds `log` and `kv` to `linker`.
pub fn add_to_linker(linker: &mut Linker<HostState>) -> wasmtime::Result<()> {
    add_log(linker)?;
    add_kv(linker)
}

fn add_log(linker: &mut Linker<HostState>) -> wasmtime::Result<()> {
    let mut log = linker.instance(&interface("log"))?;
    log.func_wrap_async(
        "write",
        |mut store: Store<'_>, (level, message): (Level, String)| {
            Box::new(async move {
                Log::write(store.data_mut(), level, message).await?;
                take_host_work(&mut store)
            })
        },
    )
}

fn add_kv(linker: &mut Linker<HostState>) -> wasmtime::Result<()> {
    let mut kv = linker.instance(&interface("kv"))?;
    kv.func_wrap_async("get", |mut store: Store<'_>, (key,): (String,)| {
        Box::new(async move {
            let answer = Kv::get(store.data_mut(), key).await;
            taken(&mut store, answer)
        })
    })?;
    kv.func_wrap_async(
        "set",
        |mut store: Store<'_>, (key, value, ttl): (String, Vec<u8>, Option<u32>)| {
            Box::new(async move {
                let answer = Kv::set(store.data_mut(), key, value, ttl).await;
                taken(&mut store, answer)
            })
        },
    )?;
    kv.func_wrap_async("delete", |mut store: Store<'_>, (key,): (String,)| {
        Box::new(async move {
            let answer = Kv::delete(store.data_mut(), key).await;
            taken(&mut store, answer)
        })
    })?;
    kv.func_wrap_async(
        "list-keys",
        |mut store: Store<'_>, (prefix, after, limit): (String, Option<String>, u32)| {
            Box::new(async move {
                let answer = Kv::list_keys(store.data_mut(), prefix, after, limit).await;
                taken(&mut store, answer)
            })
        },
    )
}
