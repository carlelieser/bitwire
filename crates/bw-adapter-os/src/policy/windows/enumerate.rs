//! The values and subkeys under a key as the registry holds them, names
//! undecoded: the registry crate's own iterators decode names lossily
//! (#619).
#![allow(unsafe_code, reason = "the registry's enumeration has no strict safe wrapper")]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_registry::Key;
use windows_result::{Error, HRESULT, Result};

/// `ERROR_NO_MORE_ITEMS`: the key changed since it was counted.
const NO_MORE_ITEMS: u32 = 259;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegQueryInfoKeyW(
        key: *mut c_void,
        class: *mut u16,
        class_len: *mut u32,
        reserved: *const u32,
        subkeys: *mut u32,
        max_subkey_len: *mut u32,
        max_class_len: *mut u32,
        values: *mut u32,
        max_value_name_len: *mut u32,
        max_value_len: *mut u32,
        security_descriptor_len: *mut u32,
        last_write_time: *mut c_void,
    ) -> u32;
    fn RegEnumValueW(
        key: *mut c_void,
        index: u32,
        name: *mut u16,
        name_len: *mut u32,
        reserved: *const u32,
        kind: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
    ) -> u32;
    fn RegEnumKeyExW(
        key: *mut c_void,
        index: u32,
        name: *mut u16,
        name_len: *mut u32,
        reserved: *const u32,
        class: *mut u16,
        class_len: *mut u32,
        last_write_time: *mut c_void,
    ) -> u32;
}

/// A value as stored: its name's wide units, its type, and its data.
pub(super) struct RawValue {
    pub name: Vec<u16>,
    pub kind: u32,
    pub data: Vec<u8>,
}

/// How many values and subkeys a key has, and the longest of each, names
/// in wide units without their ending 0 and data in bytes.
#[derive(Default)]
struct Sizes {
    subkeys: u32,
    subkey_name: u32,
    values: u32,
    value_name: u32,
    value_data: u32,
}

fn checked(code: u32) -> Result<()> {
    match code {
        0 => Ok(()),
        code => Err(Error::from_hresult(HRESULT::from_win32(code))),
    }
}

fn sizes(key: &Key) -> Result<Sizes> {
    let mut sizes = Sizes::default();
    // SAFETY: every pointer is null or to a field of `sizes`, which the call
    // writes one u32 to each; it reads nothing of ours.
    let code = unsafe {
        RegQueryInfoKeyW(
            key.as_raw(),
            null_mut(),
            null_mut(),
            null(),
            &raw mut sizes.subkeys,
            &raw mut sizes.subkey_name,
            null_mut(),
            &raw mut sizes.values,
            &raw mut sizes.value_name,
            &raw mut sizes.value_data,
            null_mut(),
            null_mut(),
        )
    };
    checked(code).map(|()| sizes)
}

/// Every value under `key`, in the registry's order.
pub(super) fn values(key: &Key) -> Result<Vec<RawValue>> {
    let sizes = sizes(key)?;
    let mut values = Vec::new();
    for index in 0..sizes.values {
        match value_at(key, index, &sizes)? {
            Some(value) => values.push(value),
            None => break,
        }
    }
    Ok(values)
}

fn value_at(key: &Key, index: u32, sizes: &Sizes) -> Result<Option<RawValue>> {
    let mut name = vec![0_u16; sizes.value_name as usize + 1];
    let mut data = vec![0_u8; sizes.value_data as usize];
    let mut name_len = sizes.value_name + 1;
    let mut data_len = sizes.value_data;
    let mut kind = 0;
    // SAFETY: `name` holds `name_len` units and `data` `data_len` bytes; the
    // call writes no more than that to them, and one u32 to each length and
    // to `kind`.
    let code = unsafe {
        RegEnumValueW(
            key.as_raw(),
            index,
            name.as_mut_ptr(),
            &raw mut name_len,
            null(),
            &raw mut kind,
            data.as_mut_ptr(),
            &raw mut data_len,
        )
    };
    if code == NO_MORE_ITEMS {
        return Ok(None);
    }
    checked(code)?;
    name.truncate(name_len as usize);
    data.truncate(data_len as usize);
    Ok(Some(RawValue { name, kind, data }))
}

/// The name of every key under `key`, as wide units.
pub(super) fn subkeys(key: &Key) -> Result<Vec<Vec<u16>>> {
    let sizes = sizes(key)?;
    let mut names = Vec::new();
    for index in 0..sizes.subkeys {
        match subkey_at(key, index, &sizes)? {
            Some(name) => names.push(name),
            None => break,
        }
    }
    Ok(names)
}

fn subkey_at(key: &Key, index: u32, sizes: &Sizes) -> Result<Option<Vec<u16>>> {
    let mut name = vec![0_u16; sizes.subkey_name as usize + 1];
    let mut name_len = sizes.subkey_name + 1;
    // SAFETY: `name` holds `name_len` units, which the call writes no more
    // than, and it writes one u32 to `name_len`; the rest are null.
    let code = unsafe {
        RegEnumKeyExW(
            key.as_raw(),
            index,
            name.as_mut_ptr(),
            &raw mut name_len,
            null(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    if code == NO_MORE_ITEMS {
        return Ok(None);
    }
    checked(code)?;
    name.truncate(name_len as usize);
    Ok(Some(name))
}
