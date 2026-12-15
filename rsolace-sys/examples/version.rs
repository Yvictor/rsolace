//! Prints the version of the linked Solace C API. Needs no broker.
//!
//!     cargo run -p rsolace-sys --example version

use std::ffi::CStr;

fn main() {
    let mut info: rsolace_sys::solClient_version_info_pt = std::ptr::null_mut();
    let rc = unsafe { rsolace_sys::solClient_version_get(&mut info) };
    assert_eq!(
        rc,
        rsolace_sys::solClient_returnCode_SOLCLIENT_OK,
        "solClient_version_get failed"
    );
    let s = |p: *const std::os::raw::c_char| {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    };
    let info = unsafe { &*info };
    println!("solclient version: {}", s(info.version_p));
    println!("solclient built:   {}", s(info.dateTime_p));
    println!("solclient variant: {}", s(info.variant_p));
}
