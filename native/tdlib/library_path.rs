//! Fixed TDLib locations shared by the offline probe and Rune authentication.
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
const LIBRARY: &str = "libtdjson.1.8.72.dylib";
#[cfg(target_os = "linux")]
const LIBRARY: &str = "libtdjson.so";
#[cfg(target_os = "windows")]
const LIBRARY: &str = "tdjson.dll";

/// Packaging sets TELERUSH_TDLIB_DEV_ROOT to the empty string at compile time
/// to omit the source-tree fallback. This is never a runtime environment lookup.
pub fn library_path() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let development_root = match option_env!("TELERUSH_TDLIB_DEV_ROOT") {
        Some("") => None,
        Some(root) => Some(Path::new(root)),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent),
    };
    resolve(&executable, development_root, |path| {
        path.canonicalize().ok()
    })
}

/// Pure selection/validation: tests inject canonical paths, never load TDLib.
fn resolve(
    executable: &Path,
    development_root: Option<&Path>,
    canonicalize: impl Fn(&Path) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let is_canonical = |path: &Path| {
        path.is_absolute()
            && canonicalize(path).is_some_and(|canonical| canonical.as_os_str() == path.as_os_str())
    };
    if !is_canonical(executable) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        // Any bundle-shaped path is fail-closed, including wrong binary names or
        // misplaced executables. Never rescue a malformed bundle with a local cache.
        let bundle_shaped = executable
            .file_name()
            .is_some_and(|name| name == "TeleRush")
            || executable.ancestors().any(|path| {
                path.extension().is_some_and(|ext| ext == "app")
                    || path
                        .file_name()
                        .is_some_and(|name| name == "Contents" || name == "MacOS")
            });
        let library = if bundle_shaped {
            let macos = executable.parent()?;
            let contents = macos.parent()?;
            let bundle = contents.parent()?;
            if executable.file_name()? != "TeleRush"
                || macos.file_name()? != "MacOS"
                || contents.file_name()? != "Contents"
                || bundle.extension()? != "app"
            {
                return None;
            }
            contents.join("Frameworks").join(LIBRARY)
        } else {
            development_root?
                .join("native/tdlib/.cache/build-1.8.72")
                .join(LIBRARY)
        };
        is_canonical(&library).then_some(library)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(sibling) = executable.parent().map(|dir| dir.join(LIBRARY))
            && is_canonical(&sibling)
        {
            return Some(sibling);
        }
        let dev = development_root?
            .join("native/tdlib/.cache/build-1.8.72")
            .join(LIBRARY);
        is_canonical(&dev).then_some(dev)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn unchanged(path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    #[test]
    fn relocated_bundle_uses_only_its_frameworks() {
        for base in ["/Applications", "/private/qa/Moved folder"] {
            let bundle = Path::new(base).join("TeleRush.app/Contents");
            let executable = bundle.join("MacOS/TeleRush");
            assert_eq!(
                resolve(&executable, Some(Path::new("/unused/source")), unchanged),
                Some(bundle.join("Frameworks").join(LIBRARY))
            );
            assert_eq!(
                resolve(&executable, None, unchanged),
                Some(bundle.join("Frameworks").join(LIBRARY))
            );
        }
    }

    #[test]
    fn malformed_bundles_never_fall_back() {
        for executable in [
            "/Applications/TeleRush.app/Contents/MacOS/renamed",
            "/Applications/TeleRush.app/TeleRush",
            "/Applications/TeleRush.app/Contents/TeleRush",
            "/Applications/not-a-bundle/Contents/MacOS/TeleRush",
            "/Applications/TeleRush.app/Contents/MacOS/nested/TeleRush",
            "/developer/TeleRush",
        ] {
            assert_eq!(
                resolve(Path::new(executable), Some(Path::new("/source")), unchanged),
                None
            );
        }
    }

    #[test]
    fn missing_or_redirected_bundle_library_never_falls_back() {
        let executable = Path::new("/Applications/TeleRush.app/Contents/MacOS/TeleRush");
        for redirected in [None, Some(PathBuf::from("/outside/libtdjson.1.8.72.dylib"))] {
            assert_eq!(
                resolve(executable, Some(Path::new("/source")), |path| {
                    if path == executable {
                        unchanged(path)
                    } else {
                        redirected.clone()
                    }
                }),
                None
            );
        }
    }

    #[test]
    fn developer_prototypes_keep_fixed_cache_path() {
        let paths = [
            "/source/app/target/debug/telerush-rune".to_owned(),
            "/source/prototypes/rune/target/debug/telerush-rune".to_owned(),
            "/source/prototypes/iced/target/debug/telerush-iced".to_owned(),
            "/source/prototypes/slint/target/debug/telerush-slint".to_owned(),
        ];
        for exe in paths {
            let executable = PathBuf::from(exe);
            assert_eq!(
                resolve(&executable, Some(Path::new("/source")), unchanged),
                Some(Path::new("/source/native/tdlib/.cache/build-1.8.72").join(LIBRARY))
            );
            assert_eq!(resolve(&executable, None, unchanged), None);
            assert_eq!(
                resolve(&executable, Some(Path::new("relative")), unchanged),
                None
            );
        }
    }

    #[test]
    fn rejects_relative_missing_and_noncanonical_executables() {
        let root = Some(Path::new("/source"));
        assert_eq!(
            resolve(Path::new("target/debug/app"), root, unchanged),
            None
        );
        assert_eq!(resolve(Path::new("/missing/app"), root, |_| None), None);
        assert_eq!(
            resolve(Path::new("/alias/app"), root, |_| {
                Some(PathBuf::from("/actual/app"))
            }),
            None
        );
        assert_eq!(
            resolve(Path::new("/source/../app"), root, |_| {
                Some(PathBuf::from("/app"))
            }),
            None
        );
    }

    #[test]
    fn rejects_noncanonical_developer_cache() {
        let executable = Path::new("/source/target/debug/app");
        assert_eq!(
            resolve(executable, Some(Path::new("/source")), |path| {
                (path == executable).then(|| path.to_path_buf())
            }),
            None
        );
        assert_eq!(
            resolve(executable, Some(Path::new("/source")), |path| {
                Some(if path == executable {
                    path.to_path_buf()
                } else {
                    PathBuf::from("/other/libtdjson.1.8.72.dylib")
                })
            }),
            None
        );
    }
}
