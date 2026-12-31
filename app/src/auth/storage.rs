use super::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
#[cfg(target_os = "macos")]
use security_framework::passwords::{get_generic_password, set_generic_password};
use serde_json::{Value, json};
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[cfg(unix)]
use crate::fs_flags::O_NOFOLLOW_ANY;
const DATABASE_KEY_FILE: &str = "database.key";
#[cfg(target_os = "macos")]
const SERVICE: &str = "io.github.fajrizky.telerush";
const API: &str = "api-credentials";
const KEYCHAIN: &str = "Allow Keychain access and try again.";
const STORAGE: &str = "Check the private TeleRush session folder.";
const KEY: &str = "The session database key is missing or invalid.";

fn session_root(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support/TeleRush")
    }
    #[cfg(target_os = "linux")]
    {
        home.join(".local/share/TeleRush")
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("TeleRush"))
            .unwrap_or_else(|| home.join("AppData/Local/TeleRush"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        home.join(".telerush")
    }
}

pub(super) enum SetupError {
    Cancelled,
    Failed(&'static str),
}

impl From<&'static str> for SetupError {
    fn from(message: &'static str) -> Self {
        Self::Failed(message)
    }
}

type Setup<T> = std::result::Result<T, SetupError>;

// A permission prompt can outlive the window. Cancellation takes precedence
// even if the user also denied the pending Keychain request.
fn checked<T>(cancelled: &impl Fn() -> bool, op: impl FnOnce() -> Result<T>) -> Setup<T> {
    if cancelled() {
        return Err(SetupError::Cancelled);
    }
    let result = op();
    if cancelled() {
        return Err(SetupError::Cancelled);
    }
    Ok(result?)
}

#[cfg(target_os = "macos")]
pub(super) fn read(account: &str) -> Result<Option<Vec<u8>>> {
    match get_generic_password(SERVICE, account) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.code() == -25300 => Ok(None), // errSecItemNotFound
        Err(_) => Err(KEYCHAIN),
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) fn read(_account: &str) -> Result<Option<Vec<u8>>> {
    Ok(None)
}

#[cfg(target_os = "macos")]
pub(super) fn write(account: &str, bytes: &[u8]) -> Result<()> {
    set_generic_password(SERVICE, account, bytes).map_err(|_| KEYCHAIN)
}

#[cfg(not(target_os = "macos"))]
pub(super) fn write(_account: &str, _bytes: &[u8]) -> Result<()> {
    Ok(())
}

fn read_local_key(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    opts.custom_flags(O_NOFOLLOW_ANY);
    let mut file = match opts.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(KEY),
    };
    let meta = file.metadata().map_err(|_| KEY)?;
    #[cfg(unix)]
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(KEY);
    }
    if !meta.is_file() || meta.len() != 32 {
        return Err(KEY);
    }
    let mut key = Vec::with_capacity(32);
    file.read_to_end(&mut key).map_err(|_| KEY)?;
    if key.len() != 32 {
        return Err(KEY);
    }
    Ok(Some(key))
}

fn write_local_key(path: &Path, key: &[u8; 32]) -> Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(0o600).custom_flags(O_NOFOLLOW_ANY);
    let mut file = opts.open(path).map_err(|_| KEY)?;
    file.write_all(key).map_err(|_| KEY)?;
    file.sync_all().map_err(|_| KEY)
}

pub(super) fn delete_local_key(_account: &str) -> Result<()> {
    Ok(())
}

fn remove_session_data(root: &Path, home: &Path) -> std::io::Result<()> {
    let expected = session_root(home);
    let metadata = match std::fs::symlink_metadata(root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
        Ok(meta) => meta,
    };
    if !metadata.is_dir() {
        return Err(std::io::Error::other("unsafe root"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let home_meta = std::fs::symlink_metadata(home)?;
        if metadata.uid() != home_meta.uid() {
            return Err(std::io::Error::other("unsafe root"));
        }
    }
    if root.canonicalize()? != expected.canonicalize()? {
        return Err(std::io::Error::other("unexpected root"));
    }
    for name in ["db", "files", DATABASE_KEY_FILE] {
        let child = root.join(name);
        match std::fs::symlink_metadata(&child) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
            Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_file(child)?,
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(child)?,
            Ok(_) => std::fs::remove_file(child)?,
        }
    }
    Ok(())
}

pub(super) fn cleanup_session(delete: impl Fn(&str) -> Result<()>) -> std::result::Result<(), ()> {
    let home = std::env::home_dir().filter(|p| p.is_absolute()).ok_or(())?;
    let root = session_root(&home);
    remove_session_data(&root, &home).map_err(|_| ())?;
    delete("database-key").map_err(|_| ())
}

pub(super) fn credentials(
    cancelled: &impl Fn() -> bool,
    submitted: Option<(String, String)>,
    read: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    write: impl Fn(&str, &[u8]) -> Result<()>,
) -> Setup<Option<(i32, String)>> {
    let embedded = option_env!("TELERUSH_API_ID").zip(option_env!("TELERUSH_API_HASH"));
    credentials_with(cancelled, submitted, read, write, embedded)
}

fn credentials_with(
    cancelled: &impl Fn() -> bool,
    submitted: Option<(String, String)>,
    read: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    write: impl Fn(&str, &[u8]) -> Result<()>,
    embedded: Option<(&str, &str)>,
) -> Setup<Option<(i32, String)>> {
    if let Some(pair) = embedded.and_then(|(id, hash)| parse(id, hash).ok()) {
        return Ok(Some(pair));
    }
    if let Some((id, hash)) = submitted {
        let (id, hash) = parse(&id, &hash)?;
        checked(cancelled, || write(API, format!("{id}:{hash}").as_bytes()))?;
        return Ok(Some((id, hash)));
    }
    // A malformed replacement must not silently reactivate legacy credentials.
    let combined = checked(cancelled, || read(API))?;
    let legacy_id = if combined.is_none() {
        checked(cancelled, || read("api-id"))?
    } else {
        None
    };
    let legacy_hash = if combined.is_none() {
        checked(cancelled, || read("api-hash"))?
    } else {
        None
    };
    select_credentials(combined, legacy_id, legacy_hash, None)
        .map(Some)
        .ok_or(SetupError::Failed(
            "This build is not configured to connect. Use a configured TeleRush build.",
        ))
}

fn select_credentials(
    combined: Option<Vec<u8>>,
    legacy_id: Option<Vec<u8>>,
    legacy_hash: Option<Vec<u8>>,
    embedded: Option<(&str, &str)>,
) -> Option<(i32, String)> {
    if let Some(pair) = embedded.and_then(|(id, hash)| parse(id, hash).ok()) {
        return Some(pair);
    }
    if let Some(bytes) = combined {
        return std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| s.split_once(':'))
            .and_then(|(id, hash)| parse(id, hash).ok());
    }
    if legacy_id.is_some() || legacy_hash.is_some() {
        return legacy_id
            .as_deref()
            .and_then(|id| std::str::from_utf8(id).ok())
            .zip(
                legacy_hash
                    .as_deref()
                    .and_then(|hash| std::str::from_utf8(hash).ok()),
            )
            .and_then(|(id, hash)| parse(id, hash).ok());
    }
    None
}

pub fn validate_credentials(id: &str, hash: &str) -> Result<()> {
    parse(id, hash).map(|_| ())
}

fn parse(id: &str, hash: &str) -> Result<(i32, String)> {
    let id = id.trim();
    let id = id
        .parse::<i32>()
        .ok()
        .filter(|n| *n > 0 && id.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("Enter an API ID from 1 to 2147483647 using digits only.")?;
    let hash = hash.trim();
    if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Enter an API hash of 32 hexadecimal characters.");
    }
    Ok((id, hash.to_owned()))
}

fn private_dir(path: &Path) -> Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    match builder.create(path) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(STORAGE),
        _ => {}
    }
    let metadata = path.symlink_metadata().map_err(|_| STORAGE)?;
    if !metadata.is_dir() {
        return Err(STORAGE);
    }
    #[cfg(unix)]
    if metadata.permissions().mode() & 0o077 != 0 {
        return Err(STORAGE);
    }
    Ok(())
}

fn database_key(
    existing: Option<Vec<u8>>,
    empty: bool,
    create: impl FnOnce() -> Setup<[u8; 32]>,
) -> Setup<[u8; 32]> {
    match existing {
        Some(key) => key.try_into().map_err(|_| SetupError::Failed(KEY)),
        None if empty => create(),
        None => Err(SetupError::Failed(KEY)),
    }
}

fn tdlib_parameters_json(db: &str, files: &str, key: [u8; 32], id: i32, hash: String) -> Value {
    json!({
        "@type":"setTdlibParameters", "@extra":"params",
        "database_directory":db,
        "files_directory":files,
        "database_encryption_key":STANDARD.encode(key),
        "use_test_dc":false, "use_file_database":true, "use_chat_info_database":true,
        "use_message_database":true, "use_secret_chats":false,
        "api_id":id, "api_hash":hash, "system_language_code":"en",
        "device_model":"TeleRush", "system_version":std::env::consts::OS,
        "application_version":env!("CARGO_PKG_VERSION")
    })
}

/// Hold an exclusive folder lock through TDLib destruction, including first-run key creation.
pub(super) fn parameters(
    cancelled: &impl Fn() -> bool,
    (id, hash): (i32, String),
) -> Setup<(Value, File)> {
    let home = std::env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or(STORAGE)?;
    let root = session_root(&home);
    private_dir(&root)?;
    let lock = File::open(&root).map_err(|_| STORAGE)?;
    lock.try_lock()
        .map_err(|_| "Cannot lock the TeleRush session. Close other instances.")?;
    let db = root.join("db");
    let files = root.join("files");
    private_dir(&db)?;
    private_dir(&files)?;
    let empty = db.read_dir().map_err(|_| STORAGE)?.next().is_none();
    let key_path = root.join(DATABASE_KEY_FILE);
    let existing = checked(cancelled, || read_local_key(&key_path))?;
    let key = database_key(existing, empty, || {
        let mut key = [0; 32];
        checked(cancelled, || getrandom::fill(&mut key).map_err(|_| KEY))?;
        checked(cancelled, || write_local_key(&key_path, &key))?;
        Ok(key)
    })?;
    let params = tdlib_parameters_json(
        db.to_str().ok_or(STORAGE)?,
        files.to_str().ok_or(STORAGE)?,
        key,
        id,
        hash,
    );
    Ok((params, lock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{Command, cancelled};
    use std::sync::mpsc;

    #[test]
    fn stop_before_or_during_a_permission_prompt() {
        let (tx, rx) = mpsc::channel();
        let stop = || cancelled(&rx);
        assert!(tx.send(Command::Cancel).is_ok());
        assert!(matches!(
            credentials(&stop, None, |_| unreachable!(), |_, _| unreachable!()),
            Err(SetupError::Cancelled)
        ));
        let prompt = |account: &str| {
            assert_eq!(account, API);
            assert!(tx.send(Command::Cancel).is_ok());
            Ok(Some(b"1".to_vec()))
        };
        let result = credentials(&stop, None, prompt, |_, _| unreachable!());
        assert!(matches!(result, Err(SetupError::Cancelled)));
        let denied = checked(&stop, || {
            drop(tx);
            Err::<(), _>(KEYCHAIN)
        });
        assert!(matches!(denied, Err(SetupError::Cancelled)));
        assert!(matches!(
            checked::<()>(&stop, || unreachable!()),
            Err(SetupError::Cancelled)
        ));
    }

    #[test]
    fn legacy_only_when_combined_item_absent() {
        let load = |combined: Option<Vec<u8>>| {
            let read = |account: &str| match account {
                API => Ok(combined.clone()),
                "api-id" if combined.is_none() => Ok(Some(b"1".to_vec())),
                "api-hash" if combined.is_none() => Ok(Some(vec![b'a'; 32])),
                _ => unreachable!(),
            };
            credentials(&|| false, None, read, |_, _| unreachable!())
        };
        assert!(matches!(load(None), Ok(Some((1, _)))));
        for bad in [vec![], vec![255], b"2:bad".to_vec()] {
            assert!(matches!(load(Some(bad)), Err(SetupError::Failed(_))));
        }
        let valid = format!("2:{}", "b".repeat(32)).into_bytes();
        assert!(matches!(load(Some(valid)), Ok(Some((2, _)))));
    }

    #[test]
    fn embedded_credentials_are_only_the_absent_storage_fallback() {
        type StoredItems = (Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>);
        let default = ("7", "c".repeat(32));
        let pair = |storage: StoredItems, embedded: Option<(&str, &str)>| {
            select_credentials(storage.0, storage.1, storage.2, embedded)
        };
        assert_eq!(
            pair((None, None, None), Some((default.0, &default.1))),
            Some((7, default.1.clone()))
        );
        let valid_combined = format!("8:{}", "d".repeat(32)).into_bytes();
        assert_eq!(
            pair(
                (Some(valid_combined), None, None),
                Some((default.0, &default.1))
            ),
            Some((7, default.1.clone()))
        );
        assert_eq!(
            pair(
                (None, Some(b"9".to_vec()), Some(vec![b'e'; 32])),
                Some((default.0, &default.1))
            ),
            Some((7, default.1.clone()))
        );
        assert_eq!(pair((None, None, None), None), None);
        assert_eq!(pair((None, None, None), Some(("bad", &default.1))), None);
        assert_eq!(
            pair(
                (None, Some(b"9".to_vec()), None),
                Some((default.0, &default.1))
            ),
            Some((7, default.1.clone()))
        );
        assert_eq!(
            pair(
                (Some(b"bad".to_vec()), None, None),
                Some((default.0, &default.1))
            ),
            Some((7, default.1.clone()))
        );
    }

    #[test]
    fn embedded_pair_precedes_storage_and_never_reads_or_writes_api_items() {
        let result = credentials_with(
            &|| false,
            None,
            |_| panic!("embedded credentials must avoid Keychain reads"),
            |_, _| panic!("embedded credentials must avoid Keychain writes"),
            Some(("7", &"c".repeat(32))),
        );
        assert!(matches!(result, Ok(Some((7, _)))));
    }

    #[test]
    fn stored_pair_and_unconfigured_error_without_embedded_pair() {
        let stored = credentials_with(
            &|| false,
            None,
            |account| match account {
                API => Ok(Some(format!("9:{}", "e".repeat(32)).into_bytes())),
                _ => panic!("legacy pair is not read when combined item exists"),
            },
            |_, _| unreachable!(),
            None,
        );
        assert!(matches!(stored, Ok(Some((9, _)))));
        let missing = credentials_with(&|| false, None, |_| Ok(None), |_, _| unreachable!(), None);
        assert!(
            matches!(missing, Err(SetupError::Failed(message)) if message.contains("not configured"))
        );
    }

    #[test]
    fn tdlib_parameters_enable_encrypted_local_databases_without_secret_or_test_dc() {
        let params = tdlib_parameters_json("/tmp/db", "/tmp/files", [9u8; 32], 42, "a".repeat(32));
        assert_eq!(params["@type"], "setTdlibParameters");
        assert_eq!(params["use_file_database"], true);
        assert_eq!(params["use_chat_info_database"], true);
        assert_eq!(params["use_message_database"], true);
        assert_eq!(params["use_test_dc"], false);
        assert_eq!(params["use_secret_chats"], false);
        assert_eq!(
            params["database_encryption_key"],
            STANDARD.encode([9u8; 32])
        );
    }

    #[test]
    fn never_replace_a_missing_or_malformed_session_key() {
        assert!(database_key(None, false, || unreachable!()).is_err());
        assert!(database_key(Some(vec![0]), true, || unreachable!()).is_err());
        assert!(database_key(Some(vec![1; 32]), false, || unreachable!()).is_ok());
        assert!(database_key(None, true, || Ok([2; 32])).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn local_key_roundtrip_and_safety_checks() {
        use std::os::unix::fs::symlink;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("telerush-local-key-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let key_path = base.join(DATABASE_KEY_FILE);
        assert_eq!(read_local_key(&key_path).unwrap(), None);

        let key = [7u8; 32];
        write_local_key(&key_path, &key).unwrap();
        let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(read_local_key(&key_path).unwrap(), Some(key.to_vec()));
        assert!(write_local_key(&key_path, &key).is_err());

        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_local_key(&key_path).is_err());

        let short_path = base.join("short.key");
        std::fs::write(&short_path, b"too-short").unwrap();
        std::fs::set_permissions(&short_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read_local_key(&short_path).is_err());

        let link_path = base.join("link.key");
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&key_path, &link_path).unwrap();
        assert!(read_local_key(&link_path).is_err());
        assert!(write_local_key(&link_path, &key).is_err());

        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_removes_only_db_files_and_local_key_without_following_child_symlinks() {
        use std::os::unix::fs::symlink;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("telerush-cleanup-{}-{nonce}", std::process::id()));
        let home = base.join("home");
        let root = home.join("Library/Application Support/TeleRush");
        let target = base.join("outside");
        std::fs::create_dir(&base).unwrap();
        std::fs::create_dir_all(root.join("db")).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(root.join("db/data"), b"private").unwrap();
        std::fs::write(root.join(DATABASE_KEY_FILE), [1u8; 32]).unwrap();
        std::fs::write(target.join("keep"), b"safe").unwrap();
        symlink(&target, root.join("files")).unwrap();
        remove_session_data(&root, &home).unwrap();
        assert!(!root.join("db").exists());
        assert!(!root.join("files").exists());
        assert!(!root.join(DATABASE_KEY_FILE).exists());
        assert_eq!(std::fs::read(target.join("keep")).unwrap(), b"safe");
        assert!(remove_session_data(&root, &home).is_ok());
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_succeeds_when_session_root_is_absent() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "telerush-cleanup-absent-{}-{nonce}",
            std::process::id()
        ));
        let home = base.join("home");
        let root = home.join("Library/Application Support/TeleRush");
        std::fs::create_dir_all(&home).unwrap();
        assert!(!root.exists());
        assert!(remove_session_data(&root, &home).is_ok());
        let _ = std::fs::remove_dir_all(base);
    }
}
