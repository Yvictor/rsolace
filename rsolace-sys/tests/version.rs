use std::ffi::CStr;

#[test]
fn linked_solclient_matches_crate_version() {
    let mut info: rsolace_sys::solClient_version_info_pt = std::ptr::null_mut();
    let rc = unsafe { rsolace_sys::solClient_version_get(&mut info) };
    assert_eq!(rc, rsolace_sys::solClient_returnCode_SOLCLIENT_OK);
    let version = unsafe { CStr::from_ptr((*info).version_p) }
        .to_str()
        .unwrap();
    assert!(
        version.contains(rsolace_sys::SOLCLIENT_API_VERSION),
        "linked solclient {version:?}, expected {}",
        rsolace_sys::SOLCLIENT_API_VERSION
    );
}
