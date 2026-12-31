//! Deferred resolution of Windows frames.
//!
//! A report written on Windows keeps, for each unresolved frame, the
//! instruction address and the module's full path. Those are internal:
//! they are stripped when a report is read, and only the demangled
//! symbol name (never a path) is kept if the lookup succeeds.

use crate::report::Report;

pub(crate) fn resolve(report: &mut Report) {
    #[cfg(windows)]
    resolve_windows(report);
    // The internal fields never leave the crate's read path.
    for frame in &mut report.backtrace {
        frame.address = None;
        frame.module_path = None;
    }
}

#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only the Windows lookup checks a name")
)]
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.chars().any(|c| c.is_control())
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "environment access is unsafe in edition 2024")]
fn resolve_windows(report: &mut Report) {
    let candidates: Vec<(usize, u64, u64, String)> = report
        .backtrace
        .iter()
        .enumerate()
        .filter(|(_, frame)| {
            frame.symbol.is_none()
                && frame.address.is_some()
                && frame.module_path.is_some()
                && frame.offset.is_some()
        })
        .filter_map(|(index, frame)| Some((index, frame.address?, frame.offset?, frame.module_path.clone()?)))
        .collect();
    if candidates.is_empty() {
        return;
    }
    // Prevent dbghelp from fetching from a configured symbol server:
    // a local PDB only. The old value is restored afterwards.
    let saved = std::env::var_os("_NT_SYMBOL_PATH");
    // SAFETY: `set_var` is safe to call from any thread except while
    // another thread reads the environment; the report read is a
    // single-threaded call here.
    unsafe {
        std::env::set_var("_NT_SYMBOL_PATH", "");
    }
    resolve_with_dbghelp(report, &candidates);
    match saved {
        Some(value) => unsafe { std::env::set_var("_NT_SYMBOL_PATH", value) },
        None => unsafe { std::env::remove_var("_NT_SYMBOL_PATH") },
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "dbghelp calls are unsafe")]
fn resolve_with_dbghelp(report: &mut Report, candidates: &[(usize, u64, u64, String)]) {
    use windows_sys::Win32::System::Diagnostics::Debug::{SymCleanup, SymInitializeW, SymSetOptions};

    // SAFETY: the calls below only touch the buffers we own; see each
    // call site.
    #[allow(unsafe_code)]
    unsafe {
        SymSetOptions(
            windows_sys::Win32::System::Diagnostics::Debug::SYMOPT_NO_PROMPTS
                | windows_sys::Win32::System::Diagnostics::Debug::SYMOPT_DEFERRED_LOADS,
        );
        if SymInitializeW(std::ptr::null_mut(), std::ptr::null(), 0) == 0 {
            return;
        }
        for &(index, address, offset, ref path) in candidates {
            let Some(base) = address.checked_sub(offset) else {
                continue;
            };
            resolve_one(index, address, base, path, report);
        }
        SymCleanup(std::ptr::null_mut());
    }
}

#[cfg(windows)]
fn resolve_one(index: usize, address: u64, base: u64, path: &str, report: &mut Report) -> Option<()> {
    let (name, displacement) = lookup_symbol(address, base, path)?;
    let frame = report.backtrace.get_mut(index)?;
    frame.symbol = Some(name);
    frame.offset = Some(displacement);
    Some(())
}

#[cfg(windows)]
fn lookup_symbol(address: u64, base: u64, path: &str) -> Option<(String, u64)> {
    let (name_units, displacement) = symbol_at(address, base, path)?;
    let name = demangle(&name_units)?;
    if !is_plain_name(&name) {
        return None;
    }
    Some((name, displacement))
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "dbghelp calls are unsafe")]
fn symbol_at(address: u64, base: u64, path: &str) -> Option<(Vec<u16>, u64)> {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SLMFLAG_NONE, SYMBOL_INFOW, SymFromAddrW, SymLoadModuleExW,
    };
    let mut path_units: Vec<u16> = path.encode_utf16().collect();
    path_units.push(0);
    let mut storage = vec![0_u8; std::mem::size_of::<SYMBOL_INFOW>() + 1024];
    let symbol_ptr = storage.as_mut_ptr() as *mut SYMBOL_INFOW;
    // SAFETY: `storage` is sized for a SYMBOL_INFOW plus 511 extra
    // UTF-16 units, and `MaxNameLen` is set below to 511, so
    // dbghelp cannot write past it. `symbol_ptr` stays valid for the
    // call because `storage` is not moved.
    #[allow(unsafe_code)]
    unsafe {
        let symbol = &mut *symbol_ptr;
        symbol.SizeOfStruct = std::mem::size_of::<SYMBOL_INFOW>() as u32;
        symbol.MaxNameLen = 511;
        let loaded = SymLoadModuleExW(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            path_units.as_ptr(),
            std::ptr::null(),
            base,
            0,
            std::ptr::null(),
            SLMFLAG_NONE,
        );
        if loaded == 0 {
            return None;
        }
        let mut displacement: u64 = 0;
        if SymFromAddrW(std::ptr::null_mut(), address, &mut displacement, symbol_ptr) == 0 {
            return None;
        }
        let name_len = usize::try_from(symbol.NameLen).ok()?;
        if name_len == 0 || name_len > 511 {
            return None;
        }
        let name_units = std::slice::from_raw_parts(symbol.Name.as_ptr(), name_len).to_vec();
        Some((name_units, displacement))
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "dbghelp call is unsafe")]
fn demangle(name_units: &[u16]) -> Option<String> {
    use windows_sys::Win32::System::Diagnostics::Debug::{UNDNAME_NAME_ONLY, UnDecorateSymbolNameW};
    let mut output = vec![0_u16; 1024];
    // SAFETY: `output` is a 1024-unit buffer and the length passed
    // is its size, so the call cannot write past it.
    #[allow(unsafe_code)]
    unsafe {
        if UnDecorateSymbolNameW(
            name_units.as_ptr(),
            output.as_mut_ptr(),
            output.len() as u32,
            UNDNAME_NAME_ONLY,
        ) == 0
        {
            return None;
        }
    }
    let end = output.iter().position(|&unit| unit == 0).unwrap_or(0);
    String::from_utf16(&output[..end]).ok()
}

#[cfg(test)]
mod tests {
    use super::is_plain_name;

    #[test]
    fn a_resolved_name_may_not_hold_a_path() {
        assert!(!is_plain_name(""));
        assert!(!is_plain_name("C:\\foo.dll"));
        assert!(!is_plain_name("a/b"));
        assert!(is_plain_name("bitwired_main"));
        assert!(is_plain_name("std::io::Error"));
    }
}
