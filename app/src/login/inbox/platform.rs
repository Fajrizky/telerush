use crate::ui::format::{MIB, now_unix};
use std::path::PathBuf;
use telerush_rune::messaging::is_safe_download_path;

pub(super) struct FileChoice {
    pub(super) path: PathBuf,
    pub(super) bytes: u64,
    pub(super) photo: bool,
}

pub(super) fn open_in_player(path: &std::path::Path) -> bool {
    if !is_safe_download_path(path) {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(path)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = path;
        false
    }
}

pub(super) fn read_clipboard_image() -> Result<FileChoice, &'static str> {
    #[cfg(target_os = "macos")]
    {
        let tmp = std::env::temp_dir()
            .canonicalize()
            .map_err(|_| "Couldn’t access temp folder.")?
            .join(format!("telerush-paste-{}.png", now_unix()));
        let script = r#"on run argv
try
    set pngData to the clipboard as «class PNGf»
    set outPath to POSIX file (item 1 of argv)
    set f to open for access outPath with write permission
    set eof f to 0
    write pngData to f
    close access f
    return "ok"
on error
    return ""
end try
end run"#;
        let out = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", script, "--"])
            .arg(&tmp)
            .output()
            .map_err(|_| "Couldn’t read clipboard image.")?;
        if !out.status.success() || String::from_utf8_lossy(&out.stdout).trim() != "ok" {
            let _ = std::fs::remove_file(&tmp);
            return Err("No PNG image found on clipboard.");
        }
        let meta = std::fs::metadata(&tmp).map_err(|_| "Couldn’t inspect pasted image.")?;
        if meta.len() == 0 || meta.len() > 10 * MIB {
            let _ = std::fs::remove_file(&tmp);
            return Err("Pasted image must be up to 10 MiB.");
        }
        Ok(FileChoice {
            path: tmp,
            bytes: meta.len(),
            photo: true,
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Clipboard image paste is currently supported on macOS.")
    }
}

pub(super) fn reveal_in_finder(path: &std::path::Path) -> bool {
    if !is_safe_download_path(path) {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .args(["-R"])
            .arg(path)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "linux")]
    {
        let target = path.parent().unwrap_or(path);
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = path;
        false
    }
}

pub(super) fn validate_file_choice(path: PathBuf) -> Result<FileChoice, &'static str> {
    let meta = path
        .symlink_metadata()
        .map_err(|_| "Couldn’t access that file.")?;
    if !path.is_absolute() || !meta.is_file() || !(1..=20 * MIB).contains(&meta.len()) {
        return Err("Choose a nonempty local file up to 20 MiB.");
    }
    let photo = meta.len() <= 10 * MIB
        && path.extension().is_some_and(|ext| {
            ["jpg", "jpeg", "png"]
                .iter()
                .any(|suffix| ext.eq_ignore_ascii_case(suffix))
        });
    Ok(FileChoice {
        path,
        bytes: meta.len(),
        photo,
    })
}

pub(super) fn open_external_url(url: &str) -> bool {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(url)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = url;
        false
    }
}

pub(super) fn choose() -> Result<Option<FileChoice>, &'static str> {
    #[cfg(target_os = "macos")]
    let output = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"try
return POSIX path of (choose file with prompt "Attach a file to TeleRush (20 MiB maximum)")
on error number -128
return ""
end try"#,
        ])
        .output()
        .map_err(|_| "Couldn’t open the file picker.")?;
    #[cfg(target_os = "linux")]
    let output = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Attach a file to TeleRush (20 MiB maximum)",
        ])
        .output()
        .map_err(|_| "Couldn’t open the file picker (install zenity).")?;
    #[cfg(target_os = "windows")]
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Title = 'Attach a file to TeleRush (20 MiB maximum)'; if ($f.ShowDialog() -eq 'OK') { $f.FileName }",
        ])
        .output()
        .map_err(|_| "Couldn’t open the file picker.")?;
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    return Err("File picker is not available on this platform.");
    #[cfg(target_os = "linux")]
    if !output.status.success() {
        return Ok(None);
    }
    #[cfg(not(target_os = "linux"))]
    if !output.status.success() {
        return Err("Couldn’t choose a file. Try again.");
    }
    let name = std::str::from_utf8(&output.stdout).map_err(|_| "Unsupported filename.")?;
    let name = name.trim_end_matches(['\r', '\n']);
    if name.is_empty() {
        return Ok(None);
    }
    validate_file_choice(PathBuf::from(name)).map(Some)
}
