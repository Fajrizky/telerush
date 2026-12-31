//! File opening with platform-specific symlink handling.
#![allow(unsafe_code)]
use std::fs::File;
#[cfg(not(target_os = "linux"))]
use std::fs::OpenOptions;
use std::io;
use std::path::Path;

#[derive(Clone, Copy)]
pub enum OpenMode {
    Read,
    ReadNonblocking,
    CreateNew { mode: u32 },
    CreateTruncate { mode: u32 },
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod linux {
    use super::*;
    use std::ffi::CString;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::raw::{c_char, c_int};
    use std::path::Component;

    unsafe extern "C" {
        fn openat(dirfd: c_int, pathname: *const c_char, flags: c_int, ...) -> c_int;
    }
    const AT_FDCWD: c_int = -100;
    const O_RDONLY: c_int = 0;
    const O_WRONLY: c_int = 1;
    const O_CREAT: c_int = 0x40;
    const O_EXCL: c_int = 0x80;
    const O_TRUNC: c_int = 0x200;
    const O_NONBLOCK: c_int = 0x800;
    #[cfg(any(
        target_arch = "x86",
        target_arch = "x86_64",
        target_arch = "csky",
        target_arch = "hexagon",
        target_arch = "loongarch64",
        target_arch = "mips",
        target_arch = "mips32r6",
        target_arch = "mips64",
        target_arch = "mips64r6",
        target_arch = "riscv32",
        target_arch = "riscv64",
        target_arch = "s390x",
        target_arch = "sparc",
        target_arch = "sparc64",
    ))]
    const O_DIRECTORY: c_int = 0x10000;
    #[cfg(any(
        target_arch = "x86",
        target_arch = "x86_64",
        target_arch = "csky",
        target_arch = "hexagon",
        target_arch = "loongarch64",
        target_arch = "mips",
        target_arch = "mips32r6",
        target_arch = "mips64",
        target_arch = "mips64r6",
        target_arch = "riscv32",
        target_arch = "riscv64",
        target_arch = "s390x",
        target_arch = "sparc",
        target_arch = "sparc64",
    ))]
    const O_NOFOLLOW: c_int = 0x20000;
    #[cfg(any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "m68k",
        target_arch = "powerpc",
        target_arch = "powerpc64",
    ))]
    const O_DIRECTORY: c_int = 0x4000;
    #[cfg(any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "m68k",
        target_arch = "powerpc",
        target_arch = "powerpc64",
    ))]
    const O_NOFOLLOW: c_int = 0x8000;
    const O_CLOEXEC: c_int = 0x80000;

    fn open_one(fd: c_int, name: &CString, flags: c_int, mode: u32) -> io::Result<OwnedFd> {
        // SAFETY: name is a valid nul-terminated path and openat returns a new owned fd.
        let raw = unsafe { openat(fd, name.as_ptr(), flags, mode as c_int) };
        if raw < 0 {
            Err(io::Error::last_os_error())
        } else {
            // SAFETY: raw is a newly-created descriptor from successful openat.
            Ok(unsafe { OwnedFd::from_raw_fd(raw) })
        }
    }

    pub(super) fn open(path: &Path, mode: OpenMode) -> io::Result<File> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "absolute path required",
            ));
        }
        let mut parts = Vec::new();
        for component in path.components() {
            match component {
                Component::RootDir | Component::CurDir => {}
                Component::Normal(part) => parts.push(part),
                Component::ParentDir | Component::Prefix(_) => {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid path"));
                }
            }
        }
        if parts.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid path"));
        }
        let root = open_one(
            AT_FDCWD,
            &CString::new("/").unwrap(),
            O_RDONLY | O_DIRECTORY | O_CLOEXEC,
            0,
        )?;
        let mut held = vec![root];
        for part in &parts[..parts.len() - 1] {
            let name = CString::new(part.as_encoded_bytes())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "nul path"))?;
            let next = open_one(
                held.last().unwrap().as_raw_fd(),
                &name,
                O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC,
                0,
            )?;
            held.push(next);
        }
        use std::os::fd::AsRawFd;
        let name = CString::new(parts.last().unwrap().as_encoded_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "nul path"))?;
        let (flags, permissions) = match mode {
            OpenMode::Read => (O_RDONLY | O_NOFOLLOW | O_CLOEXEC, 0),
            OpenMode::ReadNonblocking => (O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC, 0),
            OpenMode::CreateNew { mode } => {
                (O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, mode)
            }
            OpenMode::CreateTruncate { mode } => {
                (O_WRONLY | O_CREAT | O_TRUNC | O_NOFOLLOW | O_CLOEXEC, mode)
            }
        };
        let fd = open_one(held.last().unwrap().as_raw_fd(), &name, flags, permissions)?;
        Ok(File::from(fd))
    }
}

#[cfg(target_os = "linux")]
pub fn open_file(path: &Path, mode: OpenMode) -> io::Result<File> {
    linux::open(path, mode)
}

#[cfg(not(target_os = "linux"))]
pub fn open_file(path: &Path, mode: OpenMode) -> io::Result<File> {
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    let mut o = OpenOptions::new();
    match mode {
        OpenMode::Read => {
            o.read(true);
        }
        OpenMode::ReadNonblocking => {
            o.read(true);
            #[cfg(unix)]
            o.custom_flags(crate::fs_flags::O_NONBLOCK);
        }
        OpenMode::CreateNew { mode } => {
            o.write(true).create_new(true);
            #[cfg(unix)]
            o.mode(mode);
        }
        OpenMode::CreateTruncate { mode } => {
            o.write(true).create(true).truncate(true);
            #[cfg(unix)]
            o.mode(mode);
        }
    }
    #[cfg(unix)]
    o.custom_flags(crate::fs_flags::O_NOFOLLOW_ANY);
    o.open(path)
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn walks_without_following_any_symlinks() {
        use super::{OpenMode, open_file};
        use std::io::Read;
        use std::os::unix::fs::symlink;
        use std::path::Path;
        let dir = std::env::temp_dir().join(format!("telerush-open-{}", getrandom::u64().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("target");
        std::fs::write(&target, b"ok").unwrap();
        assert!(open_file(&dir.join("missing"), OpenMode::Read).is_err());
        assert!(open_file(Path::new("relative"), OpenMode::Read).is_err());
        assert!(open_file(&dir.join("../target"), OpenMode::Read).is_err());
        let leaf = dir.join("leaf");
        symlink(&target, &leaf).unwrap();
        assert!(open_file(&leaf, OpenMode::Read).is_err());
        let parentlink = dir.join("parent-link");
        symlink(&dir, &parentlink).unwrap();
        assert!(open_file(&parentlink.join("target"), OpenMode::Read).is_err());
        let mut file = open_file(&target, OpenMode::Read).unwrap();
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        assert_eq!(content, b"ok");
        let _ = std::fs::remove_dir_all(dir);
    }
}
