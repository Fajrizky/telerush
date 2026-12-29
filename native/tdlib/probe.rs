#[cfg(target_os = "macos")]
#[path = "library_path.rs"]
mod library_path;

pub fn before_gui() {
    let check = std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--tdlib-check");
    if !check && !std::env::args_os().skip(1).any(|arg| arg == "--tdlib") {
        return;
    }
    if probe().is_none() {
        eprintln!("TDLib offline probe failed");
        std::process::exit(1);
    }
    println!("TELERUSH_TDLIB_OK");
    if check {
        std::process::exit(0);
    }
}

#[cfg(not(target_os = "macos"))]
fn probe() -> Option<()> {
    None
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn probe() -> Option<()> {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int, c_void};

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW_LOCAL: c_int = 0x2 | 0x4;
    const REQUEST: &CStr = cr#"{"@type":"getTextEntities","text":"Hello #layang"}"#;
    const EXPECTED: &[u8] = br#"{"@type":"textEntities","entities":[{"@type":"textEntity","offset":6,"length":7,"type":{"@type":"textEntityTypeHashtag"}}]}"#;

    let library = library_path::library_path()?;
    let path = CString::new(library.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: Load only the pinned library and keep its handle for process lifetime.
    // td_execute returns a borrowed C string consumed before any further TDLib call.
    unsafe {
        let handle = dlopen(path.as_ptr(), RTLD_NOW_LOCAL);
        if handle.is_null() {
            return None;
        }
        let symbol = dlsym(handle, c"td_execute".as_ptr());
        if symbol.is_null() {
            return None;
        }
        let execute: unsafe extern "C" fn(*const c_char) -> *const c_char =
            std::mem::transmute(symbol);
        let result = execute(REQUEST.as_ptr());
        (!result.is_null() && CStr::from_ptr(result).to_bytes() == EXPECTED).then_some(())
    }
}
