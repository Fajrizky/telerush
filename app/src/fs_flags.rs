//! Architecture-correct POSIX open(2) flags shared across storage, settings, and media.
//!
//! macOS supports `O_NOFOLLOW_ANY` (rejecting symlinks in every path component).
//! Linux `O_NOFOLLOW` rejects only a symlink at the final component; use
//! `crate::fs_open` for descriptor-relative all-component protection.

#[cfg(target_os = "macos")]
pub(crate) const O_NOFOLLOW_ANY: i32 = 0x20000000;
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
pub(crate) const O_NOFOLLOW_ANY: i32 = 0x20000;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub(crate) const O_NOFOLLOW_ANY: i32 = 0x8000;
#[cfg(all(
    unix,
    not(target_os = "macos"),
    not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64")
    ))
))]
pub(crate) const O_NOFOLLOW_ANY: i32 = 0;

#[cfg(target_os = "macos")]
pub(crate) const O_NONBLOCK: i32 = 0x00000004;
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64")
))]
pub(crate) const O_NONBLOCK: i32 = 0x00000800;
#[cfg(all(
    unix,
    not(target_os = "macos"),
    not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64")
    ))
))]
pub(crate) const O_NONBLOCK: i32 = 0;
