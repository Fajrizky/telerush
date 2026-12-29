//! The legacy per-client JSON interface keeps each retry's receive queue isolated.
use super::Result;
use libloading::Library;
use serde_json::Value;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

#[path = "../../../../native/tdlib/library_path.rs"]
mod library_path;

const LOAD: &str = "Check the local TDLib 1.8.72 build.";
const FAILED: &str = "TDLib could not start securely.";
type Handle = *mut c_void;
type Create = unsafe extern "C" fn() -> Handle;
type Destroy = unsafe extern "C" fn(Handle);
type Execute = unsafe extern "C" fn(*const c_char) -> *const c_char;
type SendRequest = unsafe extern "C" fn(Handle, *const c_char);
type Receive = unsafe extern "C" fn(Handle, f64) -> *const c_char;

pub(super) struct Client {
    handle: Handle,
    destroy: Destroy,
    send: SendRequest,
    receive: Receive,
}

fn library() -> Result<&'static Library> {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    if let Some(lib) = LIBRARY.get() {
        return Ok(lib);
    }
    let path = library_path::library_path().ok_or(LOAD)?;
    // SAFETY: same trusted, pinned local build as the probe. Never unload active symbols.
    let lib = unsafe { Library::new(path) }.map_err(|_| LOAD)?;
    let _ = LIBRARY.set(lib);
    LIBRARY.get().ok_or(LOAD)
}

impl Client {
    pub(super) fn new() -> Result<Self> {
        let lib = library()?;
        // SAFETY: signatures from the pinned td_json_client.h. Parse each borrowed
        // response before the next call, and create no client until logs are off.
        unsafe {
            let execute = *lib.get::<Execute>(b"td_execute\0").map_err(|_| LOAD)?;
            for request in [
                cr#"{"@type":"setLogStream","log_stream":{"@type":"logStreamEmpty"}}"#,
                cr#"{"@type":"setLogVerbosityLevel","new_verbosity_level":0}"#,
            ] {
                let result = execute(request.as_ptr());
                if result.is_null()
                    || serde_json::from_slice::<Value>(CStr::from_ptr(result).to_bytes())
                        .map_err(|_| FAILED)?["@type"]
                        != "ok"
                {
                    return Err(FAILED);
                }
            }
            let create = *lib
                .get::<Create>(b"td_json_client_create\0")
                .map_err(|_| LOAD)?;
            let destroy = *lib
                .get::<Destroy>(b"td_json_client_destroy\0")
                .map_err(|_| LOAD)?;
            let send = *lib
                .get::<SendRequest>(b"td_json_client_send\0")
                .map_err(|_| LOAD)?;
            let receive = *lib
                .get::<Receive>(b"td_json_client_receive\0")
                .map_err(|_| LOAD)?;
            let handle = create();
            if handle.is_null() {
                return Err(FAILED);
            }
            Ok(Self {
                handle,
                destroy,
                send,
                receive,
            })
        }
    }

    pub(super) fn send(&mut self, request: Value) {
        // JSON strings escape embedded NULs, including in passwords.
        let request = CString::new(request.to_string()).expect("JSON escapes NUL");
        // SAFETY: live worker-owned client, request copied during the call.
        unsafe { (self.send)(self.handle, request.as_ptr()) }
    }

    pub(super) fn receive(&mut self) -> Result<Option<Value>> {
        // SAFETY: the worker is the sole receiver. Copy out before any further call.
        unsafe {
            let result = (self.receive)(self.handle, 0.05);
            if result.is_null() {
                return Ok(None);
            }
            serde_json::from_slice(CStr::from_ptr(result).to_bytes())
                .map(Some)
                .map_err(|_| "Invalid TDLib response.")
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: sole owner; no calls can follow destruction.
        unsafe { (self.destroy)(self.handle) }
    }
}
