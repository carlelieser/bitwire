//! The pipe's access list read back from the system, for the instance
//! made at bind and for the one made after an accept.

use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;

use bw_core::paths::Endpoint;
use tokio::net::windows::named_pipe::ClientOptions;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
use windows_sys::core::PWSTR;

use super::{Inner, accept, bind};

fn endpoint(tag: &str) -> Endpoint {
    Endpoint::Pipe(format!(r"\\.\pipe\bw-rpc-test-{}-{tag}", std::process::id()))
}

/// The access list of the pipe instance waiting for the next client, as SDDL.
fn waiting_access_list(inner: &Inner) -> String {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the handle is open while `inner` is borrowed; only the
    // descriptor is asked for, freed below.
    let status = unsafe {
        GetSecurityInfo(
            inner.next.as_raw_handle(),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    assert_eq!(status, ERROR_SUCCESS, "read the pipe's security descriptor");
    let mut text: PWSTR = null_mut();
    // SAFETY: the descriptor is the one just returned; one pointer is
    // written to `text`, and no length is asked for.
    let is_converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            null_mut(),
        )
    } != 0;
    assert!(is_converted, "as SDDL: {}", std::io::Error::last_os_error());
    // SAFETY: `text` is NUL-terminated, and both allocations are the
    // system's, each freed once after the read.
    unsafe {
        let length = (0..).take_while(|&index| *text.add(index) != 0).count();
        let sddl = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        LocalFree(descriptor);
        sddl
    }
}

fn assert_owner_only(sddl: &str) {
    let user = bw_private::current_user_sid().expect("the user's SID");
    let entries = format!("(A;;FA;;;{})(A;;FA;;;SY)", user.as_str());
    let (flags, listed) = sddl
        .strip_prefix("D:")
        .and_then(|list| list.split_once('('))
        .expect("an access list");
    assert!(flags.contains('P'), "not protected: {sddl}");
    assert_eq!(format!("({listed}"), entries);
}

#[test]
fn the_first_instance_holds_exactly_the_user_and_system() {
    let inner = bind(&endpoint("first")).expect("bind");

    assert_owner_only(&waiting_access_list(&inner));
}

#[tokio::test]
async fn an_instance_made_after_an_accept_holds_exactly_the_user_and_system() {
    let endpoint = endpoint("next");
    let Endpoint::Pipe(name) = &endpoint else {
        unreachable!("a pipe endpoint")
    };
    let mut inner = bind(&endpoint).expect("bind");
    let _client = ClientOptions::new().open(name).expect("connect");

    let _served = accept(&mut inner).await.expect("the user's own client is served");

    assert_owner_only(&waiting_access_list(&inner));
}
