use super::{Attachment, Preview, Transfer};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::File;
#[cfg(test)]
use std::fs::OpenOptions;
use std::io::{Read, copy};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

const LIMIT: u64 = 20 * 1024 * 1024;
const PREVIEW_LIMIT: u64 = 16 * 1024;
#[cfg(target_os = "macos")]
const CACHE: &str = "Library/Application Support/TeleRush/files";
#[cfg(target_os = "linux")]
const CACHE: &str = ".local/share/TeleRush/files";
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const CACHE: &str = "AppData/Local/TeleRush/files";
const FAILED: &str = "Could not save this attachment to Downloads.";
const INVALID: &str = "Choose a regular, nonempty file up to 20 MiB.";
const IMAGE: &str = "Choose a JPEG or PNG up to 10 MiB, or send it as a document.";

fn sanitize_text_field(raw: &str, max_chars: usize) -> Option<Arc<str>> {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(max_chars)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| Arc::from(trimmed))
}

pub(super) fn sanitize_file_name(raw: &str) -> Option<Arc<str>> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned = sanitize_text_field(base, 120)?;
    if matches!(&*cleaned, "." | "..") {
        return None;
    }
    Some(cleaned)
}

fn file_id(file: &Value) -> Option<i32> {
    i32::try_from(file["id"].as_i64()?)
        .ok()
        .filter(|id| *id > 0)
}

fn size(file: &Value) -> Option<u64> {
    match file["size"].as_u64()? {
        0 => file["expected_size"].as_u64(),
        n => Some(n),
    }
}

// When passing only content, the caller must check the enclosing message first.
pub(super) fn attachment(content: &Value) -> Option<Attachment> {
    if !content["self_destruct_type"].is_null()
        || content["self_destruct_in"].as_f64().unwrap_or_default() > 0.0
        || !content["ephemeral_content"].is_null()
        || content["is_secret"] == true
        || content["can_be_saved"] == false
        || content["has_protected_content"] == true
    {
        return None;
    }
    let (label, file, file_name, mime_type, dimensions) = match content["@type"].as_str()? {
        "message" if content["can_be_saved"] == true => {
            return attachment(&content["content"]);
        }
        "messagePhoto" => {
            let largest = content["photo"]["sizes"]
                .as_array()?
                .iter()
                .max_by_key(|s| {
                    let w = s["width"].as_u64().unwrap_or_default();
                    let h = s["height"].as_u64().unwrap_or_default();
                    w.saturating_mul(h)
                })?;
            let w = u32::try_from(largest["width"].as_u64().unwrap_or_default()).unwrap_or(0);
            let h = u32::try_from(largest["height"].as_u64().unwrap_or_default()).unwrap_or(0);
            let dims = (w > 0 && h > 0).then_some((w, h));
            ("Photo", &largest["photo"], None, None, dims)
        }
        "messageDocument" => {
            let doc = &content["document"];
            let name = doc["file_name"].as_str().and_then(sanitize_file_name);
            let mime = doc["mime_type"]
                .as_str()
                .and_then(|s| sanitize_text_field(s, 80));
            ("Document", &doc["document"], name, mime, None)
        }
        "messageVoiceNote" => {
            let vn = &content["voice_note"];
            let mime = vn["mime_type"]
                .as_str()
                .and_then(|s| sanitize_text_field(s, 80));
            ("Voice", &vn["voice"], None, mime, None)
        }
        "messageVideo" => {
            let vid = &content["video"];
            let name = vid["file_name"].as_str().and_then(sanitize_file_name);
            let mime = vid["mime_type"]
                .as_str()
                .and_then(|s| sanitize_text_field(s, 80));
            let w = u32::try_from(vid["width"].as_u64().unwrap_or_default()).unwrap_or(0);
            let h = u32::try_from(vid["height"].as_u64().unwrap_or_default()).unwrap_or(0);
            let dims = (w > 0 && h > 0).then_some((w, h));
            ("Video", &vid["video"], name, mime, dims)
        }
        "messageVideoNote" => {
            let vn = &content["video_note"];
            let len = u32::try_from(vn["length"].as_u64().unwrap_or_default()).unwrap_or(0);
            let dims = (len > 0).then_some((len, len));
            ("Video note", &vn["video"], None, None, dims)
        }
        _ => return None,
    };
    let size = size(file).unwrap_or_default();
    let local = &file["local"];
    let available = (1..=LIMIT).contains(&size)
        && (local["can_be_downloaded"] == true || local["is_downloading_completed"] == true);
    let local_path = if local["is_downloading_completed"] == true {
        local["path"]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && !p.components().any(|c| c == Component::ParentDir))
    } else {
        None
    };
    Some(Attachment {
        label: label.into(),
        file_name,
        mime_type,
        dimensions,
        file_id: file_id(file)?,
        size,
        status: if available {
            Transfer::Available
        } else {
            Transfer::Unavailable
        },
        progress: None,
        saved_path: None,
        local_path,
    })
}

use crate::fs_open::{OpenMode, open_file};

fn regular(path: &Path) -> Option<(File, u64)> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let file = open_file(path, OpenMode::ReadNonblocking).ok()?;
    let meta = file.metadata().ok()?;
    #[cfg(unix)]
    let single_link = meta.nlink() == 1;
    #[cfg(not(unix))]
    let single_link = true;
    (meta.is_file() && single_link && (1..=LIMIT).contains(&meta.len()))
        .then_some((file, meta.len()))
}

pub(super) fn upload(path: &Path, photo: bool, caption: &str) -> Result<Value, &'static str> {
    let (mut file, len) = regular(path).ok_or(INVALID)?;
    let local = json!({"@type":"inputFileLocal", "path":path.to_str().ok_or(INVALID)?});
    let caption_val = (!caption.trim().is_empty())
        .then(|| json!({"@type":"formattedText","text":caption,"entities":[]}));
    if !photo {
        let mut msg = json!({
            "@type":"inputMessageDocument",
            "document":{"@type":"inputDocument", "document":local, "disable_content_type_detection":true}
        });
        if let Some(c) = caption_val {
            msg["caption"] = c;
        }
        return Ok(msg);
    }
    let mut header = [0; 16];
    if len > 10 * 1024 * 1024 || file.read_exact(&mut header).is_err() {
        return Err(IMAGE);
    }
    let ext = path.extension().and_then(|s| s.to_str()).ok_or(IMAGE)?;
    let valid = match ext.to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => header.starts_with(b"\xff\xd8\xff"),
        "png" => header == *b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
        _ => false,
    };
    if !valid {
        return Err(IMAGE);
    }
    let mut msg = json!({
        "@type":"inputMessagePhoto",
        "photo":{"@type":"inputPhoto", "photo":local, "added_sticker_file_ids":[], "width":0, "height":0}
    });
    if let Some(c) = caption_val {
        msg["caption"] = c;
    }
    Ok(msg)
}

fn export(home: &Path, file: &Value) -> Option<PathBuf> {
    let path = Path::new(file["local"]["path"].as_str()?);
    if !home.is_absolute() || !path.starts_with(home.join(CACHE)) {
        return None;
    }
    let (source, len) = regular(path)?;
    if file["size"].as_u64()? != len {
        return None;
    }
    // Never use the sender's filename, extension, or executable permissions.
    let nonce = getrandom::u64().ok()?;
    let dest = home
        .join("Downloads")
        .join(format!("TeleRush-{nonce:016x}.download"));
    let mut output = open_file(&dest, OpenMode::CreateNew { mode: 0o600 }).ok()?;
    if copy(&mut source.take(len), &mut output).ok() != Some(len) {
        let _ = std::fs::remove_file(dest);
        return None;
    }
    Some(dest)
}

pub fn is_safe_download_path(path: &Path) -> bool {
    let Some(home) = std::env::home_dir() else {
        return false;
    };
    is_safe_download_path_in(&home, path)
}

fn is_safe_download_path_in(home: &Path, path: &Path) -> bool {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return false;
    }
    let expected_parent = home.join("Downloads");
    let Some(parent) = path.parent() else {
        return false;
    };
    if parent != expected_parent {
        return false;
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.starts_with("TeleRush-") && name.ends_with(".download"))
}

pub fn read_text_preview(path: &Path) -> Preview {
    let Some((file, len)) = regular(path) else {
        return Preview::Unreadable;
    };
    let mut buf = Vec::with_capacity(len.min(PREVIEW_LIMIT) as usize);
    if file.take(PREVIEW_LIMIT).read_to_end(&mut buf).is_err() {
        return Preview::Unreadable;
    }
    if buf.contains(&0) {
        return Preview::Binary;
    }
    match String::from_utf8(buf) {
        Ok(content) => Preview::Text {
            content,
            truncated: len > PREVIEW_LIMIT,
        },
        Err(_) => Preview::Binary,
    }
}

#[derive(Default)]
pub(super) struct Transfers {
    pending: HashSet<i32>,
}

pub(super) type TransferUpdate = (
    i32,
    Transfer,
    Option<u8>,
    Option<&'static str>,
    Option<PathBuf>,
);

impl Transfers {
    pub(super) fn download(&mut self, a: &Attachment) -> Result<Value, &'static str> {
        if !matches!(a.status, Transfer::Available | Transfer::Failed)
            || a.file_id <= 0
            || !(1..=LIMIT).contains(&a.size)
            || !self.pending.insert(a.file_id)
        {
            return Err("Attachment unavailable, already requested, or over 20 MiB.");
        }
        Ok(json!({
            "@type":"downloadFile", "@extra":format!("msg:media:{}", a.file_id),
            "file_id":a.file_id, "priority":16, "offset":0, "limit":LIMIT, "synchronous":true
        }))
    }

    pub(super) fn update(&mut self, v: &Value) -> Option<TransferUpdate> {
        self.handle(v, |file| export(&std::env::home_dir()?, file))
    }

    fn handle(
        &mut self,
        v: &Value,
        save: impl FnOnce(&Value) -> Option<PathBuf>,
    ) -> Option<TransferUpdate> {
        let (id, file, reply) = match v["@type"].as_str()? {
            "updateFile" => (file_id(&v["file"])?, &v["file"], false),
            "file" | "error" => {
                let id = v["@extra"]
                    .as_str()?
                    .strip_prefix("msg:media:")?
                    .parse()
                    .ok()?;
                (id, v, true)
            }
            _ => return None,
        };
        if !self.pending.contains(&id) {
            return None;
        }
        let complete = file["local"]["is_downloading_completed"] == true;
        if !reply
            && !complete
            && file["local"]["is_downloading_active"] != false
            && size(file).is_none_or(|n| n <= LIMIT)
        {
            // The synchronous reply is definitive even if a stale update says inactive.
            let progress = file["local"]["downloaded_size"]
                .as_u64()
                .zip(size(file))
                .filter(|(downloaded, total)| *total > 0 && *downloaded <= *total)
                .map(|(downloaded, total)| {
                    ((downloaded as u128 * 100) / total as u128).min(99) as u8
                });
            return Some((id, Transfer::Downloading, progress, None, None));
        }
        self.pending.remove(&id);
        if size(file).is_some_and(|n| n > LIMIT) {
            return Some((
                id,
                Transfer::Unavailable,
                None,
                Some("Attachment exceeds 20 MiB."),
                None,
            ));
        }
        if v["@type"] == "error" {
            Some((id, Transfer::Failed, None, Some(FAILED), None))
        } else if complete && file["@type"] == "file" && file_id(file) == Some(id) {
            if let Some(dest) = save(file) {
                Some((
                    id,
                    Transfer::Saved,
                    None,
                    Some("Saved to Downloads."),
                    Some(dest),
                ))
            } else {
                Some((id, Transfer::Failed, None, Some(FAILED), None))
            }
        } else {
            Some((id, Transfer::Failed, None, Some(FAILED), None))
        }
    }
}

pub fn decode_bmp_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return None;
    }
    let data_offset = u32::from_le_bytes(bytes[10..14].try_into().ok()?) as usize;
    let dib_size = u32::from_le_bytes(bytes[14..18].try_into().ok()?);
    if dib_size < 40 {
        return None;
    }
    let raw_w = i32::from_le_bytes(bytes[18..22].try_into().ok()?);
    let raw_h = i32::from_le_bytes(bytes[22..26].try_into().ok()?);
    let planes = u16::from_le_bytes(bytes[26..28].try_into().ok()?);
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().ok()?);
    let compression = u32::from_le_bytes(bytes[30..34].try_into().ok()?);
    if planes != 1 || compression != 0 || !matches!(bpp, 24 | 32) {
        return None;
    }
    let width = u32::try_from(raw_w).ok()?;
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs();
    if width == 0 || height == 0 || width > 1024 || height > 1024 {
        return None;
    }
    let bytes_per_pixel = (bpp / 8) as usize;
    let row_stride = (width as usize).checked_mul(bytes_per_pixel)?.div_ceil(4) * 4;
    let required = data_offset.checked_add(row_stride.checked_mul(height as usize)?)?;
    if bytes.len() < required {
        return None;
    }
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..(height as usize) {
        let src_y = if top_down {
            y
        } else {
            (height as usize) - 1 - y
        };
        let row_start = data_offset + src_y * row_stride;
        for x in 0..(width as usize) {
            let s = row_start + x * bytes_per_pixel;
            let d = (y * (width as usize) + x) * 4;
            rgba[d] = bytes[s + 2];
            rgba[d + 1] = bytes[s + 1];
            rgba[d + 2] = bytes[s];
            rgba[d + 3] = if bytes_per_pixel == 4 {
                bytes[s + 3]
            } else {
                255
            };
        }
    }
    Some((width, height, rgba))
}

pub fn load_image_preview(path: &Path, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let (mut file, _) = regular(path)?;
    let mut bytes = Vec::new();
    file.by_ref().take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT || bytes.is_empty() {
        return None;
    }
    if bytes.starts_with(b"BM") {
        return decode_bmp_rgba(&bytes);
    }
    #[cfg(target_os = "macos")]
    {
        let mut rand = [0u8; 8];
        getrandom::fill(&mut rand).ok()?;
        let tmp =
            std::env::temp_dir().join(format!("telerush-thumb-{}.bmp", u64::from_ne_bytes(rand)));
        let max_dim = max_dim.clamp(32, 1024);
        let status = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "bmp", "-Z", &max_dim.to_string()])
            .arg(path)
            .arg("--out")
            .arg(&tmp)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok();
        let decoded = if status.is_some_and(|s| s.success()) {
            std::fs::read(&tmp).ok().and_then(|b| decode_bmp_rgba(&b))
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp);
        decoded
    }
    #[cfg(target_os = "linux")]
    {
        let mut rand = [0u8; 8];
        getrandom::fill(&mut rand).ok()?;
        let tmp =
            std::env::temp_dir().join(format!("telerush-thumb-{}.bmp", u64::from_ne_bytes(rand)));
        let max_dim = max_dim.clamp(32, 1024);
        let resize = format!("{max_dim}x{max_dim}>");
        let converted = std::process::Command::new("convert")
            .arg(path)
            .args(["-resize", &resize])
            .arg(&tmp)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
            || std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(path)
                .args([
                    "-vf",
                    &format!("scale='min({max_dim},iw)':'min({max_dim},ih)':force_original_aspect_ratio=decrease"),
                ])
                .arg(&tmp)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        let decoded = if converted {
            std::fs::read(&tmp).ok().and_then(|b| decode_bmp_rgba(&b))
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp);
        decoded
    }
    #[cfg(target_os = "windows")]
    {
        let mut rand = [0u8; 8];
        getrandom::fill(&mut rand).ok()?;
        let tmp =
            std::env::temp_dir().join(format!("telerush-thumb-{}.bmp", u64::from_ne_bytes(rand)));
        let max_dim = max_dim.clamp(32, 1024);
        let script = r#"
Add-Type -AssemblyName System.Drawing
$img = [System.Drawing.Image]::FromFile($env:TR_SRC)
$max = [int]$env:TR_MAX
$scale = [Math]::Min(1.0, [Math]::Min($max / $img.Width, $max / $img.Height))
$w = [Math]::Max(1, [int]($img.Width * $scale))
$h = [Math]::Max(1, [int]($img.Height * $scale))
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.DrawImage($img, 0, 0, $w, $h)
$bmp.Save($env:TR_DST, [System.Drawing.Imaging.ImageFormat]::Bmp)
$g.Dispose(); $bmp.Dispose(); $img.Dispose()
"#;
        let ok = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("TR_SRC", path)
            .env("TR_DST", &tmp)
            .env("TR_MAX", max_dim.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        let decoded = if ok {
            std::fs::read(&tmp).ok().and_then(|b| decode_bmp_rgba(&b))
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp);
        decoded
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = max_dim;
        None
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn sandbox(test: impl FnOnce(&Path)) {
        let home = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("telerush-media-{}", getrandom::u64().unwrap()));
        fs::create_dir(&home).unwrap();
        fs::create_dir_all(home.join(CACHE)).unwrap();
        fs::create_dir(home.join("Downloads")).unwrap();
        test(&home);
        fs::remove_dir_all(home).unwrap();
    }

    fn document() -> Value {
        json!({"@type":"messageDocument","document":{
            "file_name":"../../untrusted.command",
            "document":{"@type":"file","id":7,"size":3,"local":{"can_be_downloaded":true}}
        }})
    }

    #[test]
    fn only_savable_media() {
        let mut message = json!({"@type":"message","content":document(),"can_be_saved":false});
        assert!(attachment(&message).is_none());
        message["can_be_saved"] = json!(true);
        let doc_att = attachment(&message).unwrap();
        assert_eq!(doc_att.file_id, 7);
        assert_eq!(doc_att.file_name.as_deref(), Some("untrusted.command"));
        message["self_destruct_type"] = json!({"@type":"messageSelfDestructTypeImmediately"});
        assert!(attachment(&message).is_none());
        let mut photo = json!({"@type":"messagePhoto","photo":{"sizes":[
            {"width":20,"height":20,"photo":{"id":1}},
            {"width":10,"height":10,"photo":{"id":2}}
        ]}});
        let photo_att = attachment(&photo).unwrap();
        assert_eq!(photo_att.file_id, 1);
        assert_eq!(photo_att.dimensions, Some((20, 20)));
        photo["is_secret"] = json!(true);
        assert!(attachment(&photo).is_none());
        assert!(attachment(&json!({"@type":"messageVideo"})).is_none());
        let voice = attachment(&json!({
            "@type":"messageVoiceNote",
            "voice_note":{"mime_type":"audio/ogg","voice":{"id":9,"size":1024,"local":{"can_be_downloaded":true}}}
        }))
        .expect("voice attachment");
        assert_eq!(voice.label.as_ref(), "Voice");
        assert_eq!(voice.file_id, 9);
        let video = attachment(&json!({
            "@type":"messageVideo",
            "video":{"file_name":"clip.mp4","mime_type":"video/mp4","width":640,"height":360,"video":{"id":10,"size":2048,"local":{"can_be_downloaded":true}}}
        }))
        .expect("video attachment");
        assert_eq!(video.label.as_ref(), "Video");
        assert_eq!(video.dimensions, Some((640, 360)));
    }

    #[test]
    fn uploads_require_regular_files_and_matching_headers() {
        sandbox(|home| {
            let path = home.join("test.PNG");
            fs::write(&path, b"definitely not a PNG").unwrap();
            assert!(upload(&path, true, "").is_err());
            let doc = upload(&path, false, "doc caption").unwrap();
            assert_eq!(doc["document"]["@type"], "inputDocument");
            assert_eq!(doc["document"]["document"]["@type"], "inputFileLocal");
            assert_eq!(doc["caption"]["text"], "doc caption");
            fs::write(&path, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
            let photo = upload(&path, true, "").unwrap();
            assert_eq!(photo["photo"]["@type"], "inputPhoto");
            assert_eq!(photo["photo"]["photo"]["@type"], "inputFileLocal");
            assert!(photo["caption"].is_null());
            symlink(&path, home.join("link")).unwrap();
            assert!(upload(&home.join("link"), false, "").is_err());
            assert!(upload(home, false, "").is_err());
            File::create(&path).unwrap().set_len(LIMIT + 1).unwrap();
            assert!(upload(&path, false, "").is_err());
        });
    }

    #[test]
    fn exact_size_limits_at_selection() {
        sandbox(|home| {
            let path = home.join("sample.jpg");
            fs::write(&path, [0xff, 0xd8, 0xff]).unwrap();
            let f = OpenOptions::new().write(true).open(&path).unwrap();
            f.set_len(10 * 1024 * 1024).unwrap();
            assert!(upload(&path, true, "").is_ok());
            f.set_len(10 * 1024 * 1024 + 1).unwrap();
            assert!(upload(&path, true, "").is_err());
            f.set_len(LIMIT).unwrap();
            assert!(upload(&path, false, "").is_ok());
            f.set_len(LIMIT + 1).unwrap();
            assert!(upload(&path, false, "").is_err());
        });
    }

    #[test]
    fn only_explicit_requests_export_once() {
        sandbox(|home| {
            let mut transfers = Transfers::default();
            let mut a = attachment(&document()).unwrap();
            let path = home.join(CACHE).join("script.command");
            fs::write(&path, b"abc").unwrap();
            let mut file = document()["document"]["document"].clone();
            file["local"] = json!({"is_downloading_completed":true,"path":path});
            let update = json!({"@type":"updateFile","file":file});
            let save = |f: &Value| export(home, f);
            assert!(transfers.handle(&update, save).is_none());
            let request = transfers.download(&a).unwrap();
            assert_eq!(request["@extra"], "msg:media:7");
            assert_eq!(request["limit"], LIMIT);
            assert!(transfers.download(&a).is_err());
            assert!(transfers.handle(&update, save).unwrap().1 == Transfer::Saved);
            file["@extra"] = request["@extra"].clone();
            assert!(transfers.handle(&file, save).is_none());
            let mut entries = fs::read_dir(home.join("Downloads")).unwrap();
            let dest = entries.next().unwrap().unwrap().path();
            assert_eq!(dest.extension().unwrap(), "download");
            assert_eq!(fs::read(dest).unwrap(), b"abc");
            assert!(entries.next().is_none());
            a.size = LIMIT + 1;
            assert!(transfers.download(&a).is_err());
        });
    }

    #[test]
    fn download_progress_is_validated_and_capped_until_completion() {
        let mut transfers = Transfers::default();
        let a = attachment(&document()).unwrap();
        transfers.download(&a).unwrap();
        let update = |downloaded, total| {
            json!({
                "@type":"updateFile","file":{
                    "id":7,"size":total,"local":{"downloaded_size":downloaded}
                }
            })
        };
        assert_eq!(transfers.update(&update(25, 100)).unwrap().2, Some(25));
        assert_eq!(transfers.update(&update(500, 100)).unwrap().2, None);
        assert_eq!(transfers.update(&update(10, 0)).unwrap().2, None);
        assert_eq!(transfers.update(&update(-1, 100)).unwrap().2, None);
        assert_eq!(transfers.update(&update(100, 100)).unwrap().2, Some(99));
    }

    #[test]
    fn rejects_escape_and_linked_directories() {
        sandbox(|home| {
            let cache = home.join(CACHE);
            let outside = home.join("outside");
            fs::write(&outside, b"abc").unwrap();
            symlink(home, cache.join("link")).unwrap();
            let save = |path: &Path| export(home, &json!({"size":3,"local":{"path":path}}));
            assert!(save(&outside).is_none());
            assert!(save(&cache.join("../../../../outside")).is_none());
            assert!(save(&cache.join("link/outside")).is_none());
            let source = cache.join("source");
            fs::write(&source, b"abc").unwrap();
            fs::remove_dir(home.join("Downloads")).unwrap();
            symlink(&cache, home.join("Downloads")).unwrap();
            assert!(save(&source).is_none());
        });
    }

    #[test]
    fn decode_bmp_rgba_and_load_image_preview() {
        // Minimal 2x1 24-bit uncompressed bottom-up BMP (pixel 0 = red, pixel 1 = blue).
        let mut bmp = vec![0u8; 54 + 8];
        let bmp_len = bmp.len() as u32;
        bmp[0..2].copy_from_slice(b"BM");
        bmp[2..6].copy_from_slice(&bmp_len.to_le_bytes());
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&2i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        // BGR pixels (padded to 8 bytes row stride).
        bmp[54..57].copy_from_slice(&[0, 0, 255]); // red
        bmp[57..60].copy_from_slice(&[255, 0, 0]); // blue

        let (w, h, rgba) = decode_bmp_rgba(&bmp).expect("valid BMP");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, vec![255, 0, 0, 255, 0, 0, 255, 255]);
        assert!(decode_bmp_rgba(b"not a bmp").is_none());

        sandbox(|home| {
            let path = home.join("sample.bmp");
            fs::write(&path, &bmp).unwrap();
            let (lw, lh, lrgba) = load_image_preview(&path, 320).expect("load BMP preview");
            assert_eq!((lw, lh), (2, 1));
            assert_eq!(lrgba, rgba);
        });
    }
}
