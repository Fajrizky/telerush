#![deny(unsafe_code)]

pub mod auth;
pub mod diagnostics;
#[cfg(unix)]
pub(crate) mod fs_flags;
pub mod icons;
pub mod messaging;
pub mod settings;
