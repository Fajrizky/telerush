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

#[cfg(any(unix, target_os = "windows"))]
const REQUEST: &std::ffi::CStr = cr#"{"@type":"getTextEntities","text":"Hello #layang"}"#;
#[cfg(any(unix, target_os = "windows"))]
const EXPECTED: &[u8] = br#"{"@type":"textEntities","entities":[{"@type":"textEntity","offset":6,"length":7,"type":{"@type":"textEntityTypeHashtag"}}]}"#;

#[cfg(not(any(unix, target_os = "windows")))]
fn probe() -> Option<()> {
    None
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn probe() -> Option<()> {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int, c_void};

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    // RTLD_NOW | RTLD_LOCAL (macOS: 0x2 | 0x4; Linux/POSIX: 0x2 | 0x0).
    #[cfg(target_os = "macos")]
    const RTLD_NOW_LOCAL: c_int = 0x2 | 0x4;
    #[cfg(not(target_os = "macos"))]
    const RTLD_NOW_LOCAL: c_int = 0x2;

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

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn probe() -> Option<()> {
    use std::ffi::CStr;
    use std::os::raw::{c_char, c_void};
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    }

    let library = library_path::library_path()?;
    let wide: Vec<u16> = library
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: Load only the pinned library and keep its handle for process lifetime.
    // td_execute returns a borrowed C string consumed before any further TDLib call.
    unsafe {
        let handle = LoadLibraryW(wide.as_ptr());
        if handle.is_null() {
            return None;
        }
        let symbol = GetProcAddress(handle, c"td_execute".as_ptr());
        if symbol.is_null() {
            return None;
        }
        let execute: unsafe extern "C" fn(*const c_char) -> *const c_char =
            std::mem::transmute(symbol);
        let result = execute(REQUEST.as_ptr());
        (!result.is_null() && CStr::from_ptr(result).to_bytes() == EXPECTED).then_some(())
    }
}
