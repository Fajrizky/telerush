use super::*;
use rune::{
    Link, LinkPaint, LiveRegion, MaintainVisibleContentPosition, Pixels, PopupItem, PopupMenu,
    ScrollAnchor, Span, SurfaceFit, auto_grow, rich,
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};
use telerush_rune::diagnostics::{self, Diagnostics, format_bytes_short};
use telerush_rune::icons::{self, IconKind};
use telerush_rune::messaging::{
    Attachment, Chat, ChatKind, ConnectionState, EntityKind, ForumTopic, Message, Preview,
    ReplyInfo, Request, RichMedia, Snapshot, Transfer, is_safe_download_path, load_image_preview,
    read_text_preview,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Folder {
    #[default]
    All,
    Unread,
    Pinned,
    Drafts,
    Muted,
    Archived,
}

impl Folder {
    fn title(self) -> &'static str {
        match self {
            Self::All => "Chats",
            Self::Unread => "Unread",
            Self::Pinned => "Pinned",
            Self::Drafts => "Drafts",
            Self::Muted => "Muted",
            Self::Archived => "Archived",
        }
    }

    fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::All),
            1 => Some(Self::Unread),
            2 => Some(Self::Pinned),
            3 => Some(Self::Drafts),
            4 => Some(Self::Muted),
            5 => Some(Self::Archived),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SortOrder {
    #[default]
    Recent,
    UnreadFirst,
    NameAsc,
}

impl SortOrder {
    fn next(self) -> Self {
        match self {
            Self::Recent => Self::UnreadFirst,
            Self::UnreadFirst => Self::NameAsc,
            Self::NameAsc => Self::Recent,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::UnreadFirst => "Unread",
            Self::NameAsc => "A-Z",
        }
    }
}

// Owned by Step::Ready, including any unsent content. A late picker result
// must match the exact invocation, not just a chat in a subsequent session.
#[derive(Default)]
pub(super) struct Inbox {
    snapshot: Snapshot,
    selected: Option<i64>,
    last_chat: Option<i64>,
    list_anchor: Option<ScrollAnchor>,
    search: TextEdit,
    folder: Folder,
    sort: SortOrder,
    pinned: HashSet<i64>,
    find_open: bool,
    find: TextEdit,
    find_active: usize,
    selected_message: Option<i64>,
    highlighted_message: Option<i64>,
    copied_msg: Option<(i64, i64)>,
    editing_message: Option<(i64, i64)>,
    deleting_message: Option<(i64, i64)>,
    replying_to: Option<(i64, ReplyInfo)>,
    forwarding: Option<(i64, i64, Arc<str>)>,
    global_search_open: bool,
    new_chat_open: bool,
    new_chat_query: TextEdit,
    confirm_leave: Option<i64>,
    confirm_url: Option<String>,
    info_open: bool,
    viewer_copied: bool,
    settings_open: bool,
    settings_notice: Option<&'static str>,
    diagnostics_open: bool,
    diagnostics_paused: bool,
    diagnostics_stop: Option<Arc<AtomicBool>>,
    diagnostics: Diagnostics,
    diagnostics_status: Option<&'static str>,
    viewing_attachment: Option<AttachmentView>,
    thumbnails: HashMap<PathBuf, (u32, u32, Pixels)>,
    #[cfg_attr(test, allow(dead_code))]
    thumb_pending: HashSet<PathBuf>,
    narrow: Cell<bool>,
    drafts: HashMap<i64, TextEdit>,
    topic_drafts: HashMap<(i64, i64), TextEdit>,
    last_topic: Option<i64>,
    draft: TextEdit,
    choosing: Option<Arc<()>>,
    file: Option<FileChoice>,
    error: Option<&'static str>,
    focus_message: bool,
    account_open: bool,
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.stop_diagnostics_poller();
    }
}

impl Inbox {
    fn stop_diagnostics_poller(&mut self) {
        if let Some(stop) = self.diagnostics_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

struct FileChoice {
    path: PathBuf,
    bytes: u64,
    photo: bool,
}

struct AttachmentView {
    opener_key: String,
    label: Arc<str>,
    file_name: Option<Arc<str>>,
    mime_type: Option<Arc<str>>,
    size: u64,
    dimensions: Option<(u32, u32)>,
    saved_path: Option<PathBuf>,
    preview: Preview,
}

const MIB: u64 = 1024 * 1024;

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn day_key(ts: i64) -> i64 {
    ts.div_euclid(86_400)
}

// Howard Hinnant's civil-from-days algorithm (UTC, pure Rust).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

fn month_abbr(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

fn format_time_hhmm(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let secs = ts.rem_euclid(86_400);
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h:02}:{m:02}")
}

fn format_sidebar_date(ts: i64, now_ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let d = day_key(ts);
    let today = day_key(now_ts);
    if d == today {
        format_time_hhmm(ts)
    } else if d == today - 1 {
        "Yesterday".to_owned()
    } else {
        let (_, m, day) = civil_from_days(d);
        format!("{} {day}", month_abbr(m))
    }
}

fn format_divider_date(ts: i64, now_ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let d = day_key(ts);
    let today = day_key(now_ts);
    if d == today {
        "Today".to_owned()
    } else if d == today - 1 {
        "Yesterday".to_owned()
    } else {
        let (y, m, day) = civil_from_days(d);
        format!("{} {day}, {y}", month_abbr(m))
    }
}

fn open_in_player(path: &std::path::Path) -> bool {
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

fn read_clipboard_image() -> Result<FileChoice, &'static str> {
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

fn reveal_in_finder(path: &std::path::Path) -> bool {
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

fn message_meta_text(m: &Message) -> String {
    let mut parts = Vec::new();
    if m.date > 0 {
        parts.push(format_time_hhmm(m.date));
    }
    if m.edited {
        parts.push("Edited".to_owned());
    }
    if m.pending {
        parts.push("Sending…".to_owned());
    } else if m.failed {
        parts.push("Failed".to_owned());
    } else if m.read {
        parts.push("✓✓ Read".to_owned());
    } else if m.outgoing {
        parts.push("✓ Sent".to_owned());
    }
    parts.join(" · ")
}

fn attachment_summary(file: &Attachment) -> String {
    let mut parts = vec![plain_name(&file.label)];
    if let Some(name) = &file.file_name {
        parts.push(plain_name(name));
    }
    if let Some(mime) = &file.mime_type {
        parts.push(plain_name(mime));
    }
    parts.push(format_bytes(file.size));
    if let Some((w, h)) = file.dimensions {
        parts.push(format!("{w}×{h}"));
    }
    parts.join(" · ")
}

fn validate_file_choice(path: PathBuf) -> Result<FileChoice, &'static str> {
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

#[derive(Debug, PartialEq, Eq)]
enum InlineSpan {
    Plain(String),
    Code(String),
    Link(String),
}

#[derive(Debug, PartialEq, Eq)]
enum RichBlock {
    Paragraph(Vec<InlineSpan>),
    CodeBlock(String),
}

fn parse_inline_spans(line: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut buf = String::new();
    let mut rest = line;
    let flush_plain = |buf: &mut String, spans: &mut Vec<InlineSpan>| {
        if !buf.is_empty() {
            spans.push(InlineSpan::Plain(std::mem::take(buf)));
        }
    };
    while !rest.is_empty() {
        if let Some(after_tick) = rest.strip_prefix('`')
            && let Some(end) = after_tick.find('`')
            && end > 0
        {
            flush_plain(&mut buf, &mut spans);
            spans.push(InlineSpan::Code(after_tick[..end].to_owned()));
            rest = &after_tick[end + 1..];
            continue;
        }
        if (rest.starts_with("https://") || rest.starts_with("http://"))
            && (buf.is_empty() || buf.ends_with(char::is_whitespace) || buf.ends_with('('))
        {
            let raw_end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"'))
                .unwrap_or(rest.len());
            let mut url = &rest[..raw_end];
            while url.ends_with(['.', ',', ';', ':', '!', '?']) {
                url = &url[..url.len() - 1];
            }
            if url.len() > "https://".len() {
                flush_plain(&mut buf, &mut spans);
                spans.push(InlineSpan::Link(url.to_owned()));
                rest = &rest[url.len()..];
                continue;
            }
        }
        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            buf.push(ch);
            rest = chars.as_str();
        }
    }
    flush_plain(&mut buf, &mut spans);
    spans
}

fn parse_rich_blocks(input: &str) -> Vec<RichBlock> {
    let mut blocks = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(start) = rest.find("```") {
            let before = rest[..start].trim_end_matches('\n');
            if !before.trim().is_empty() {
                blocks.push(RichBlock::Paragraph(parse_inline_spans(before)));
            }
            let after_open = &rest[start + 3..];
            let code_start = after_open.find('\n').map_or(0, |i| i + 1);
            let body = &after_open[code_start..];
            if let Some(end) = body.find("```") {
                let code = body[..end].trim_end_matches('\n').to_owned();
                if !code.is_empty() {
                    blocks.push(RichBlock::CodeBlock(code));
                }
                rest = body[end + 3..].trim_start_matches('\n');
            } else {
                let code = body.trim_end_matches('\n').to_owned();
                if !code.is_empty() {
                    blocks.push(RichBlock::CodeBlock(code));
                }
                break;
            }
        } else {
            blocks.push(RichBlock::Paragraph(parse_inline_spans(rest)));
            break;
        }
    }
    blocks
}

fn open_external_url(url: &str) -> bool {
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

fn choose() -> Result<Option<FileChoice>, &'static str> {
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

fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    if bytes < KIB {
        format!("{bytes} B")
    } else if bytes < MIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    }
}

fn initials(title: &str) -> String {
    let mut out = String::new();
    for word in title.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            for upper in ch.to_uppercase() {
                out.push(upper);
            }
            if out.chars().count() >= 2 {
                break;
            }
        }
    }
    if out.is_empty() { "#".to_owned() } else { out }
}

fn plain_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                '�'
            } else {
                c
            }
        })
        .collect()
}

fn chat_accessible_label(chat: &Chat) -> String {
    let preview = if chat.typing {
        "Typing…".to_owned()
    } else if chat.last_outgoing && !chat.preview.is_empty() {
        format!(
            "{} {}",
            if chat.last_read { "Read" } else { "Sent" },
            plain_name(&chat.preview)
        )
    } else {
        plain_name(&chat.preview)
    };
    let muted = if chat.muted { ", Muted" } else { "" };
    format!(
        "{}, {} unread{muted}, {preview}",
        plain_name(&chat.title),
        chat.unread
    )
}

fn opening_status(failed: bool) -> &'static str {
    if failed {
        "Couldn’t open this chat."
    } else {
        "Opening chat…"
    }
}

fn chat_key(id: i64) -> String {
    format!("chat-{id}")
}
fn message_key(chat: i64, id: i64) -> String {
    format!("msg-{chat}-{id}")
}

fn messages_version(messages: &[Message]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    messages.len().hash(&mut h);
    for m in messages {
        m.id.hash(&mut h);
        m.sender.as_ref().hash(&mut h);
        m.outgoing.hash(&mut h);
        m.text.as_ref().hash(&mut h);
        m.entities.hash(&mut h);
        m.pending.hash(&mut h);
        m.failed.hash(&mut h);
        m.date.hash(&mut h);
        m.edited.hash(&mut h);
        m.read.hash(&mut h);
        m.reply_to.hash(&mut h);
        m.reactions.hash(&mut h);
        m.rich_media.hash(&mut h);
        match &m.attachment {
            None => 0u8.hash(&mut h),
            Some(a) => {
                1u8.hash(&mut h);
                a.label.as_ref().hash(&mut h);
                a.file_name.as_deref().hash(&mut h);
                a.size.hash(&mut h);
                std::mem::discriminant(&a.status).hash(&mut h);
                a.saved_path.hash(&mut h);
            }
        }
    }
    h.finish()
}

fn topic_key(chat: i64, thread_id: i64) -> String {
    format!("topic-{chat}-{thread_id}")
}

fn chats_version(inbox: &Inbox, row_indices: &[usize]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    inbox.selected.hash(&mut h);
    inbox.pinned.len().hash(&mut h);
    for &idx in row_indices {
        if let Some(c) = inbox.snapshot.chats.get(idx) {
            c.id.hash(&mut h);
            c.title.as_ref().hash(&mut h);
            c.preview.as_ref().hash(&mut h);
            c.kind.hash(&mut h);
            c.is_forum.hash(&mut h);
            c.member_count.hash(&mut h);
            c.unread.hash(&mut h);
            c.marked_unread.hash(&mut h);
            c.pinned.hash(&mut h);
            c.typing.hash(&mut h);
            c.online.hash(&mut h);
            c.status.as_ref().hash(&mut h);
            c.muted.hash(&mut h);
            c.archived.hash(&mut h);
            c.server_draft.hash(&mut h);
            c.last_date.hash(&mut h);
            c.last_outgoing.hash(&mut h);
            c.last_read.hash(&mut h);
            inbox.pinned.contains(&c.id).hash(&mut h);
            inbox.draft_text(c.id).hash(&mut h);
        }
    }
    h.finish()
}
fn field_key(id: i64) -> String {
    format!("draft-{id}")
}
fn timeline_key(id: i64) -> String {
    format!("history-{id}")
}

impl Login {
    fn inbox(&self) -> Option<&Inbox> {
        match &self.step {
            Step::Ready(i) => Some(i),
            _ => None,
        }
    }

    fn request(&mut self, request: Request) {
        if self.inbox().is_some()
            && !self
                .commands
                .as_ref()
                .is_some_and(|tx| tx.send(Command::Messaging(request)).is_ok())
        {
            self.step = Step::Stopped;
        }
    }

    fn select(&mut self, id: Option<i64>, tx: &mut Tx) {
        self.select_with_jump(id, None, tx);
    }

    fn select_with_jump(&mut self, id: Option<i64>, jump: Option<i64>, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if let Some(id) = id {
            if !i.snapshot.chats.iter().any(|chat| chat.id == id) {
                return;
            }
            tx.read_anchors("chat-rows", 1, |s: &mut Login, anchors, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.list_anchor = anchors.into_iter().next();
                }
            });
        }
        let mut saved_draft: Option<(i64, i64, String)> = None;
        if let Some(old) = i.selected {
            let tid = i.snapshot.active_topic.unwrap_or(0);
            let old_server_draft = i
                .snapshot
                .chats
                .iter()
                .find(|c| c.id == old)
                .and_then(|c| c.server_draft.as_deref())
                .map(str::to_owned);
            let draft = std::mem::take(&mut i.draft);
            let txt = draft.text.clone();
            if let Some(tid) = i.snapshot.active_topic {
                if !draft.text.is_empty() {
                    i.topic_drafts.insert((old, tid), draft);
                } else {
                    i.topic_drafts.remove(&(old, tid));
                }
            } else if !draft.text.is_empty() {
                i.drafts.insert(old, draft);
            } else {
                i.drafts.remove(&old);
            }
            if id != Some(old)
                && (tid == 0
                    && old_server_draft.as_deref() != Some(txt.trim())
                    && (!txt.is_empty() || old_server_draft.is_some())
                    || (tid != 0 && !txt.is_empty()))
            {
                saved_draft = Some((old, tid, txt));
            }
        }
        i.last_topic = None;
        i.selected = id;
        i.account_open = false;
        i.settings_open = false;
        i.settings_notice = None;
        i.diagnostics_open = false;
        i.diagnostics_status = None;
        i.stop_diagnostics_poller();
        i.viewing_attachment = None;
        i.viewer_copied = false;
        i.find_open = false;
        i.find = TextEdit::default();
        i.find_active = 0;
        i.selected_message = None;
        i.highlighted_message = jump;
        i.copied_msg = None;
        i.editing_message = None;
        i.deleting_message = None;
        i.replying_to = None;
        i.confirm_leave = None;
        i.confirm_url = None;
        i.info_open = false;
        i.choosing = None;
        i.file = None;
        i.error = None;
        i.focus_message = id.is_some();
        if let Some(id) = id {
            i.last_chat = Some(id);
            i.draft = i.drafts.remove(&id).unwrap_or_else(|| {
                let mut edit = TextEdit::default();
                if let Some(sd) = i
                    .snapshot
                    .chats
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| c.server_draft.as_deref())
                {
                    edit.text = sd.to_owned();
                }
                edit
            });
            if i.snapshot.active == Some(id) {
                i.focus_message = false;
                tx.focus(field_key(id), true);
            }
            if let Some((old, tid, text)) = saved_draft {
                self.request(Request::SaveDraft {
                    chat: old,
                    thread_id: tid,
                    text,
                });
            }
            if let Some(message_id) = jump {
                self.request(Request::JumpToMessage {
                    chat: id,
                    message_id,
                });
            } else {
                self.request(Request::Open(id));
            }
        } else {
            if let Some(anchor) = i.list_anchor.take() {
                tx.scroll_to_anchor(anchor);
            }
            if let Some(id) = i.last_chat {
                tx.scroll_into_view(chat_key(id));
                tx.focus_when_shown(chat_key(id), true);
            }
            if let Some((old, tid, text)) = saved_draft {
                self.request(Request::SaveDraft {
                    chat: old,
                    thread_id: tid,
                    text,
                });
            }
            self.request(Request::Close);
        }
    }

    fn jump_to_message(&mut self, chat_id: i64, message_id: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected == Some(chat_id) && i.snapshot.active == Some(chat_id) {
            i.highlighted_message = Some(message_id);
            if i.snapshot.messages.iter().any(|m| m.id == message_id) {
                tx.scroll_into_view(message_key(chat_id, message_id));
                return;
            }
            self.request(Request::JumpToMessage {
                chat: chat_id,
                message_id,
            });
        } else {
            self.select_with_jump(Some(chat_id), Some(message_id), tx);
        }
    }

    fn save_current_draft(i: &mut Inbox, chat: i64) {
        let draft = std::mem::take(&mut i.draft);
        if let Some(tid) = i.snapshot.active_topic {
            if !draft.text.is_empty() {
                i.topic_drafts.insert((chat, tid), draft);
            } else {
                i.topic_drafts.remove(&(chat, tid));
            }
        } else if !draft.text.is_empty() {
            i.drafts.insert(chat, draft);
        } else {
            i.drafts.remove(&chat);
        }
    }

    fn open_topic(&mut self, chat: i64, thread_id: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected != Some(chat) {
            return;
        }
        Self::save_current_draft(i, chat);
        i.last_topic = Some(thread_id);
        i.draft = i
            .topic_drafts
            .remove(&(chat, thread_id))
            .unwrap_or_default();
        i.snapshot.active_topic = Some(thread_id);
        i.snapshot.viewing_all_messages = false;
        i.selected_message = None;
        i.editing_message = None;
        i.deleting_message = None;
        i.replying_to = None;
        i.forwarding = None;
        i.find_open = false;
        i.find = TextEdit::default();
        i.find_active = 0;
        i.confirm_url = None;
        i.error = None;
        tx.focus_when_shown(field_key(chat), true);
        self.request(Request::OpenTopic { chat, thread_id });
    }

    fn open_chat_context_menu(&mut self, id: i64, anchor: rune::PointerPress, tx: &mut Tx) {
        let Some(i) = self.inbox() else {
            return;
        };
        let Some(c) = i.snapshot.chats.iter().find(|c| c.id == id) else {
            return;
        };
        let is_forum = c.is_forum;
        let is_pinned = i.is_pinned(c);
        let is_muted = c.muted;
        let is_archived = c.archived;
        let is_unread = c.unread > 0 || c.marked_unread;
        let has_draft = i.has_draft(id);
        let title = plain_name(&c.title);
        let mut menu = PopupMenu::new()
            .item(PopupItem::new(
                "open",
                if is_forum {
                    "Open community"
                } else {
                    "Open chat"
                },
            ))
            .item(PopupItem::new(
                "pin",
                if is_pinned { "Unpin" } else { "Pin" },
            ))
            .item(PopupItem::new(
                "mute",
                if is_muted { "Unmute" } else { "Mute" },
            ))
            .item(PopupItem::new(
                "unread",
                if is_unread {
                    "Mark as read"
                } else {
                    "Mark as unread"
                },
            ))
            .item(PopupItem::new(
                "archive",
                if is_archived { "Unarchive" } else { "Archive" },
            ))
            .item(PopupItem::new("info", "Chat info"))
            .separator();
        if has_draft {
            menu = menu.item(PopupItem::new("clear-draft", "Clear draft"));
        }
        menu = menu.item(PopupItem::new("copy-title", "Copy name"));
        tx.popup_menu(menu, anchor, move |s: &mut Login, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            match action {
                "open" => s.select(Some(id), tx),
                "pin" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        let currently = i
                            .snapshot
                            .chats
                            .iter()
                            .find(|c| c.id == id)
                            .is_some_and(|c| i.is_pinned(c));
                        let next = !currently;
                        if next {
                            i.pinned.insert(id);
                            tx.scroll_into_view(chat_key(id));
                        } else {
                            i.pinned.remove(&id);
                        }
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            c.pinned = next;
                        }
                        Some(next)
                    } else {
                        None
                    };
                    if let Some(pinned) = next {
                        s.request(Request::SetPinned { chat: id, pinned });
                    }
                }
                "mute" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            c.muted = !c.muted;
                            Some(c.muted)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(muted) = next {
                        s.request(Request::SetMuted { chat: id, muted });
                    }
                }
                "unread" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            let mark_unread = !(c.unread > 0 || c.marked_unread);
                            c.marked_unread = mark_unread;
                            if !mark_unread {
                                c.unread = 0;
                            }
                            Some(mark_unread)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(unread) = next {
                        s.request(Request::SetUnread { chat: id, unread });
                    }
                }
                "archive" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            c.archived = !c.archived;
                            Some(c.archived)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(archived) = next {
                        s.request(Request::SetArchived { chat: id, archived });
                    }
                }
                "info" => {
                    if s.inbox().is_some_and(|i| i.selected != Some(id)) {
                        s.select(Some(id), tx);
                    }
                    if let Step::Ready(i) = &mut s.step {
                        i.info_open = true;
                    }
                }
                "clear-draft" => {
                    if let Step::Ready(i) = &mut s.step {
                        if i.selected == Some(id) {
                            i.draft = TextEdit::default();
                        }
                        i.drafts.remove(&id);
                        i.topic_drafts.retain(|(cid, _), _| *cid != id);
                    }
                }
                "copy-title" => tx.copy(title.clone()),
                _ => {}
            }
        });
    }

    fn open_message_context_menu(
        &mut self,
        chat: i64,
        msg_id: i64,
        anchor: rune::PointerPress,
        tx: &mut Tx,
    ) {
        let Some(i) = self.inbox() else {
            return;
        };
        let Some(c) = i.active(chat) else {
            return;
        };
        let Some(m) = i.snapshot.messages.iter().find(|m| m.id == msg_id) else {
            return;
        };
        let closed_topic = i.snapshot.active_topic.is_some_and(|tid| {
            i.snapshot
                .topics
                .iter()
                .any(|t| t.thread_id == tid && t.closed)
        });
        let can_send = c.can_send && !closed_topic;
        let can_edit_delete =
            m.outgoing && !m.pending && !m.failed && !m.text.is_empty() && can_send;
        let copy_text = m.text.to_string();
        let snippet: String = m.text.replace('\n', " ").chars().take(80).collect();
        let reply_info = ReplyInfo {
            message_id: msg_id,
            sender: if m.outgoing {
                "You".into()
            } else {
                plain_name(&m.sender).into()
            },
            snippet: if snippet.is_empty() {
                "Attachment".into()
            } else {
                snippet.into()
            },
        };
        let att_status = m
            .attachment
            .as_ref()
            .map(|a| (a.status, a.size <= 20 * MIB));
        let mut menu = PopupMenu::new();
        if can_send {
            menu = menu.item(PopupItem::new("reply", "Reply"));
        }
        if !copy_text.is_empty() {
            menu = menu.item(PopupItem::new("copy", "Copy text"));
        }
        menu = menu.item(PopupItem::new("forward", "Forward…"));
        if let Some((status, downloadable)) = att_status {
            match status {
                Transfer::Saved => {
                    menu = menu.item(PopupItem::new("view", "View attachment"));
                }
                Transfer::Available if downloadable => {
                    menu = menu.item(PopupItem::new("download", "Download attachment"));
                }
                _ => {}
            }
        }
        if can_edit_delete {
            menu = menu
                .separator()
                .item(PopupItem::new("edit", "Edit"))
                .item(PopupItem::new("delete", "Delete"));
        }
        menu = menu
            .separator()
            .item(PopupItem::new("react:👍", "React 👍"))
            .item(PopupItem::new("react:❤️", "React ❤️"))
            .item(PopupItem::new("react:🔥", "React 🔥"))
            .item(PopupItem::new("react:😂", "React 😂"));
        if menu.entries.is_empty() {
            return;
        }
        let existing_reactions = m.reactions.clone();
        let is_msg_pinned = i
            .snapshot
            .pinned_message
            .as_ref()
            .is_some_and(|p| p.message_id == msg_id);
        menu = menu.item(PopupItem::new(
            "pin-msg",
            if is_msg_pinned {
                "Unpin message"
            } else {
                "Pin message"
            },
        ));
        tx.popup_menu(menu, anchor, move |s: &mut Login, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            if action == "pin-msg" {
                s.request(Request::PinMessage {
                    chat,
                    message_id: msg_id,
                    pin: !is_msg_pinned,
                });
                return;
            }
            if let Some(emoji) = action.strip_prefix("react:") {
                let already_chosen = existing_reactions
                    .iter()
                    .any(|r| r.emoji.as_ref() == emoji && r.chosen);
                s.request(Request::ToggleReaction {
                    chat,
                    message_id: msg_id,
                    emoji: emoji.to_owned(),
                    add: !already_chosen,
                });
                return;
            }
            match action {
                "reply" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.replying_to = Some((chat, reply_info.clone()));
                        i.editing_message = None;
                        i.selected_message = None;
                        tx.focus(field_key(chat), true);
                    }
                }
                "copy" => {
                    tx.copy(copy_text.clone());
                    if let Step::Ready(i) = &mut s.step {
                        i.copied_msg = Some((chat, msg_id));
                    }
                }
                "forward" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.forwarding = Some((chat, msg_id, reply_info.snippet.clone()));
                        i.selected_message = None;
                    }
                }
                "edit" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.editing_message = Some((chat, msg_id));
                        i.replying_to = None;
                        i.deleting_message = None;
                        i.draft.text = copy_text.clone();
                        tx.focus(field_key(chat), true);
                    }
                }
                "delete" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.deleting_message = Some((chat, msg_id));
                    }
                }
                "view" => s.open_viewer(chat, msg_id, tx),
                "download" => {
                    if s.inbox().and_then(|i| i.active(chat)).is_some() {
                        s.request(Request::Download {
                            chat,
                            message: msg_id,
                        });
                    }
                }
                _ => {}
            }
        });
    }

    fn close_topic(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected != Some(chat) {
            return;
        }
        Self::save_current_draft(i, chat);
        let prev = i.snapshot.active_topic.or(i.last_topic);
        i.draft = i.drafts.remove(&chat).unwrap_or_default();
        i.snapshot.active_topic = None;
        i.snapshot.viewing_all_messages = false;
        i.selected_message = None;
        i.editing_message = None;
        i.deleting_message = None;
        i.replying_to = None;
        i.forwarding = None;
        i.find_open = false;
        i.find = TextEdit::default();
        i.find_active = 0;
        i.confirm_url = None;
        i.error = None;
        if let Some(tid) = prev {
            tx.focus_when_shown(topic_key(chat, tid), true);
        }
        self.request(Request::CloseTopic(chat));
    }

    fn open_all_messages(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected != Some(chat) {
            return;
        }
        Self::save_current_draft(i, chat);
        i.draft = i.drafts.remove(&chat).unwrap_or_default();
        i.snapshot.active_topic = None;
        i.snapshot.viewing_all_messages = true;
        i.selected_message = None;
        i.error = None;
        tx.focus_when_shown(field_key(chat), true);
        self.request(Request::OpenAllMessages(chat));
    }

    fn submit_message(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if !i.active(chat).is_some_and(|c| c.can_send)
            || i.file.is_some()
            || i.draft.is_composing()
            || i.draft.text.trim().is_empty()
        {
            return;
        }
        if i.draft.text.chars().count() > 4096 {
            i.error = Some("Shorten the message to 4,096 characters or fewer.");
            return;
        }
        i.error = None;
        let text = std::mem::take(&mut i.draft).text.clone();
        if let Some((edit_chat, message)) = i.editing_message.take()
            && edit_chat == chat
        {
            self.request(Request::Edit {
                chat,
                message,
                text,
            });
        } else if let Some((reply_chat, info)) = i.replying_to.take()
            && reply_chat == chat
        {
            self.request(Request::Reply {
                chat,
                reply_to: info.message_id,
                text,
            });
        } else {
            self.request(Request::Send { chat, text });
        }
        tx.focus(field_key(chat), true);
        tx.scroll_to_bottom_instant(timeline_key(chat));
    }

    fn drop_files(&mut self, chat: i64, paths: &[PathBuf], tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none() || i.file.is_some() {
            return;
        }
        let Some(first) = paths.first() else {
            return;
        };
        match validate_file_choice(first.clone()) {
            Ok(choice) => {
                i.error = None;
                i.file = Some(choice);
                tx.focus_when_shown("Cancel", true);
            }
            Err(err) => {
                i.error = Some(err);
            }
        }
    }

    fn cancel_edit(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step
            && let Some((chat, _)) = i.editing_message.take()
        {
            i.draft = TextEdit::default();
            tx.focus(field_key(chat), true);
        }
    }

    fn close_url_confirm(&mut self) {
        if let Step::Ready(i) = &mut self.step {
            i.confirm_url = None;
        }
    }

    fn toggle_info(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.info_open = !i.info_open;
            if i.info_open {
                tx.focus_when_shown("Close info", true);
            } else {
                tx.focus("Info", true);
            }
        }
    }

    fn close_info(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.info_open = false;
            tx.focus("Info", true);
        }
    }

    fn pick(&mut self, chat: i64) {
        let Some(handle) = self.picker.clone() else {
            return;
        };
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none() || i.choosing.is_some() || i.file.is_some() {
            return;
        }
        i.error = None;
        let token = Arc::new(());
        i.choosing = Some(token.clone());
        std::thread::spawn(move || {
            let result = choose();
            handle.update(move |s, tx| {
                let Step::Ready(i) = &mut s.step else { return };
                if !i.choosing.as_ref().is_some_and(|t| Arc::ptr_eq(t, &token)) {
                    return;
                }
                i.choosing = None;
                if i.active(chat).is_none() {
                    return;
                }
                match result {
                    Ok(file) => i.file = file,
                    Err(message) => i.error = Some(message),
                }
                tx.focus(if i.file.is_some() { "Cancel" } else { "Attach" }, true);
            });
        });
    }

    fn cancel_file(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.file = None;
            tx.focus("Attach", true);
        }
    }

    fn close_account(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.account_open = false;
            tx.focus("Account", true);
        }
    }

    pub(super) fn shortcut_search(&mut self, tx: &mut Tx) {
        let should_close =
            matches!(&self.step, Step::Ready(i) if i.narrow.get() && i.selected.is_some());
        if should_close {
            self.select(None, tx);
            tx.focus_when_shown("search-chats", true);
        } else if matches!(self.step, Step::Ready(_)) {
            tx.focus("search-chats", true);
        }
    }

    pub(super) fn shortcut_folder(&mut self, idx: usize, tx: &mut Tx) {
        let Some(folder) = Folder::from_index(idx) else {
            return;
        };
        if let Step::Ready(i) = &mut self.step {
            i.folder = folder;
            i.settings_open = false;
            i.diagnostics_open = false;
            if i.narrow.get() && i.selected.is_some() {
                self.select(None, tx);
            }
        }
        if folder == Folder::Archived {
            self.request(Request::LoadArchive);
        }
    }

    pub(super) fn shortcut_step_chat(&mut self, delta: isize, tx: &mut Tx) {
        let target_id = {
            let Some(i) = self.inbox() else { return };
            let filtered = i.filtered_chat_indices();
            if filtered.is_empty() {
                return;
            }
            let current_pos = i.selected.and_then(|sel| {
                filtered
                    .iter()
                    .position(|&idx| i.snapshot.chats[idx].id == sel)
            });
            let next_pos = match current_pos {
                Some(pos) => {
                    (pos as isize + delta).clamp(0, (filtered.len() - 1) as isize) as usize
                }
                None if delta >= 0 => 0,
                None => filtered.len() - 1,
            };
            i.snapshot.chats[filtered[next_pos]].id
        };
        self.select(Some(target_id), tx);
    }

    pub(super) fn shortcut_find(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step
            && !i.settings_open
            && let Some(id) = i.selected
            && i.active(id).is_some()
        {
            i.find_open = true;
            tx.focus_when_shown("find-in-chat", true);
        }
    }

    pub(super) fn shortcut_settings(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.settings_open = true;
            i.settings_notice = None;
            i.diagnostics_open = false;
            i.stop_diagnostics_poller();
            i.viewing_attachment = None;
            i.account_open = false;
            tx.focus_when_shown("Done", true);
        }
    }

    fn start_diagnostics_poller(&mut self) {
        let Some(handle) = self.picker.clone() else {
            return;
        };
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        i.stop_diagnostics_poller();
        if !i.diagnostics_open || i.diagnostics_paused {
            return;
        }
        #[cfg(not(test))]
        {
            let stop = Arc::new(AtomicBool::new(false));
            i.diagnostics_stop = Some(Arc::clone(&stop));
            let pid = i.diagnostics.pid();
            let need_ram = !i.diagnostics.sys_loaded();
            let initial_fp = i.diagnostics.latest().and_then(|s| s.footprint_bytes);
            std::thread::spawn(move || {
                let mut tick: u64 = 0;
                let mut last_fp = initial_fp;
                while !stop.load(Ordering::Relaxed) {
                    let include_fp = diagnostics::should_probe_footprint(tick);
                    let include_disk = diagnostics::should_probe_disk(tick);
                    let include_ram = tick == 0 && need_ram;
                    let res = diagnostics::probe_staggered(
                        pid,
                        include_fp,
                        include_disk,
                        include_ram,
                        last_fp,
                    );
                    if let Some(fp) = res.sample.and_then(|s| s.footprint_bytes) {
                        last_fp = Some(fp);
                    }
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    handle.update(move |s, _| {
                        if let Step::Ready(i) = &mut s.step
                            && i.diagnostics_open
                            && !i.diagnostics_paused
                        {
                            i.diagnostics.apply_probe(res);
                        }
                    });
                    tick = tick.wrapping_add(1);
                    for _ in 0..10 {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            });
        }
        #[cfg(test)]
        {
            let _ = handle;
        }
    }

    fn spawn_diagnostics_refresh(&self) {
        #[cfg(not(test))]
        {
            let Some(handle) = self.picker.clone() else {
                return;
            };
            let Step::Ready(i) = &self.step else {
                return;
            };
            let pid = i.diagnostics.pid();
            let need_ram = !i.diagnostics.sys_loaded();
            let last_fp = i.diagnostics.latest().and_then(|s| s.footprint_bytes);
            std::thread::spawn(move || {
                let res = diagnostics::probe_staggered(pid, true, true, need_ram, last_fp);
                handle.update(move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && i.diagnostics_open
                    {
                        i.diagnostics.apply_probe(res);
                    }
                });
            });
        }
    }

    pub(super) fn toggle_diagnostics(&mut self, tx: &mut Tx) {
        let (opened, paused) = if let Step::Ready(i) = &mut self.step {
            i.diagnostics_open = !i.diagnostics_open;
            if i.diagnostics_open {
                i.settings_open = false;
                i.viewing_attachment = None;
                i.account_open = false;
                i.diagnostics_status = Some(if i.diagnostics_paused {
                    "Live updates paused."
                } else {
                    "Diagnostics updated."
                });
                tx.focus_when_shown("Close diagnostics", true);
                (true, i.diagnostics_paused)
            } else {
                i.diagnostics_status = None;
                i.stop_diagnostics_poller();
                tx.focus_when_shown("Diagnostics", true);
                (false, false)
            }
        } else {
            return;
        };
        if opened {
            if paused {
                self.spawn_diagnostics_refresh();
            } else {
                self.start_diagnostics_poller();
            }
        }
    }

    fn toggle_diagnostics_live(&mut self) {
        let resume = if let Step::Ready(i) = &mut self.step {
            i.diagnostics_paused = !i.diagnostics_paused;
            if i.diagnostics_paused {
                i.stop_diagnostics_poller();
                i.diagnostics_status = Some("Live updates paused.");
                false
            } else {
                i.diagnostics_status = Some("Live updates resumed.");
                true
            }
        } else {
            return;
        };
        if resume {
            self.start_diagnostics_poller();
        }
    }

    fn close_diagnostics(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.diagnostics_open = false;
            i.diagnostics_status = None;
            i.stop_diagnostics_poller();
            tx.focus_when_shown("Diagnostics", true);
        }
    }

    fn refresh_diagnostics(&mut self) {
        if let Step::Ready(i) = &mut self.step {
            i.diagnostics_status = Some("Diagnostics updated.");
        }
        self.spawn_diagnostics_refresh();
    }

    pub(super) fn queue_photo_thumbnails(&mut self) {
        #[cfg(not(test))]
        {
            let Some(handle) = self.picker.clone() else {
                return;
            };
            let Step::Ready(i) = &mut self.step else {
                return;
            };
            let mut to_load = Vec::new();
            for m in &i.snapshot.messages {
                if i.thumbnails.len() + i.thumb_pending.len() + to_load.len() >= 64 {
                    break;
                }
                let Some(a) = &m.attachment else {
                    continue;
                };
                let is_img = a.label.as_ref() == "Photo"
                    || a.mime_type
                        .as_deref()
                        .is_some_and(|mt| mt.starts_with("image/"));
                if !is_img {
                    continue;
                }
                let Some(path) = a.saved_path.as_ref().or(a.local_path.as_ref()) else {
                    continue;
                };
                if i.thumbnails.contains_key(path) || i.thumb_pending.contains(path) {
                    continue;
                }
                i.thumb_pending.insert(path.clone());
                to_load.push(path.clone());
            }
            for path in to_load {
                let handle = handle.clone();
                std::thread::spawn(move || {
                    let loaded = load_image_preview(&path, 320);
                    handle.update(move |s, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.thumb_pending.remove(&path);
                            if let Some((w, h, rgba)) = loaded
                                && i.thumbnails.len() < 64
                            {
                                i.thumbnails
                                    .insert(path, (w, h, Pixels::from_rgba(w, h, rgba)));
                            }
                        }
                    });
                });
            }
        }
    }

    fn open_viewer(&mut self, chat: i64, message_id: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none() {
            return;
        }
        let Some(m) = i.snapshot.messages.iter().find(|m| m.id == message_id) else {
            return;
        };
        let Some(file) = &m.attachment else {
            return;
        };
        let is_image = file.label.as_ref() == "Photo"
            || file
                .mime_type
                .as_deref()
                .is_some_and(|mt| mt.starts_with("image/"));
        let source_path = file.saved_path.as_ref().or(file.local_path.as_ref());
        let preview = match source_path {
            Some(path) if is_image => match load_image_preview(path, 800) {
                Some((width, height, rgba)) => Preview::Image {
                    width,
                    height,
                    rgba,
                },
                None => Preview::Unreadable,
            },
            Some(path) => read_text_preview(path),
            None => Preview::Unreadable,
        };
        i.viewing_attachment = Some(AttachmentView {
            opener_key: format!("view-{chat}-{message_id}"),
            label: file.label.clone(),
            file_name: file.file_name.clone(),
            mime_type: file.mime_type.clone(),
            size: file.size,
            dimensions: file.dimensions,
            saved_path: file.saved_path.clone().or_else(|| file.local_path.clone()),
            preview,
        });
        i.viewer_copied = false;
        tx.focus_when_shown("Close viewer", true);
    }

    fn close_viewer(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step
            && let Some(view) = i.viewing_attachment.take()
        {
            i.viewer_copied = false;
            tx.focus_when_shown(view.opener_key, true);
        }
    }

    fn close_settings(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.settings_open = false;
            i.settings_notice = None;
            tx.focus_when_shown("Settings", true);
        }
    }

    fn toggle_find(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.find_open = !i.find_open;
            if i.find_open {
                tx.focus_when_shown("find-in-chat", true);
            } else {
                i.find_active = 0;
                tx.focus("Find", true);
            }
        }
    }

    fn close_find(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.find_open = false;
            i.find_active = 0;
            tx.focus("Find", true);
        }
    }

    fn step_find(&mut self, chat: i64, forward: bool, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        let matches = i.find_matches(chat);
        if matches.is_empty() {
            i.find_active = 0;
            return;
        }
        let len = matches.len();
        let cur = i.find_active % len;
        let next = if forward {
            (cur + 1) % len
        } else {
            (cur + len - 1) % len
        };
        i.find_active = next;
        tx.scroll_into_view(message_key(chat, matches[next]));
    }

    pub(super) fn shortcut_paste_image(&mut self, tx: &mut Tx) {
        let chat = self.inbox().and_then(|i| i.selected);
        if let Some(id) = chat {
            self.paste_image_from_clipboard(id, tx);
        }
    }

    fn paste_image_from_clipboard(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none_or(|c| !c.can_photo) {
            i.error = Some("This chat doesn’t allow photos.");
            return;
        }
        match read_clipboard_image() {
            Ok(choice) => {
                i.error = None;
                i.file = Some(choice);
                tx.focus_when_shown("Send photo", true);
            }
            Err(note) => {
                i.error = Some(note);
            }
        }
    }

    fn attach(&mut self, chat: i64, photo: bool, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        let Some(c) = i.active(chat) else { return };
        if !(if photo {
            c.can_photo && i.file.as_ref().is_some_and(|f| f.photo)
        } else {
            c.can_document
        }) {
            return;
        }
        let Some(file) = i.file.take() else { return };
        let caption = std::mem::take(&mut i.draft.text);
        i.draft = TextEdit::default();
        self.request(Request::Attach {
            chat,
            path: file.path,
            photo,
            caption,
        });
        tx.focus("Attach", true);
    }

    fn read_visible(&mut self, chat: i64, tx: &mut Tx) {
        // Mounted rows include overscan. Ask the last committed viewport
        // instead, and intersect with the current incoming messages.
        tx.read_anchors("message-rows", 300, move |s: &mut Login, anchors, _| {
            let Some(i) = s.inbox() else { return };
            if i.active(chat).is_none() {
                return;
            }
            let ids: Vec<_> = i
                .snapshot
                .messages
                .iter()
                .filter(|m| {
                    let key = message_key(chat, m.id);
                    !m.outgoing
                        && !m.pending
                        && !m.failed
                        && m.id > 0
                        && anchors.iter().any(|a| a.key == key)
                })
                .map(|m| m.id)
                .collect();
            if !ids.is_empty() {
                s.request(Request::Read { chat, ids });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, KeyEvent, Runtime};
    use std::sync::mpsc::{Receiver, TryRecvError};
    use telerush_rune::messaging::Attachment;
    use telerush_rune::messaging::{ContactHit, TextEntity};

    fn frame(rt: &mut Runtime<Login>) {
        rt.frame(0.016);
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    fn key(rt: &mut Runtime<Login>, key: Key) {
        rt.key(KeyEvent::from(key));
        frame(rt);
    }

    fn event(rt: &mut Runtime<Login>, active: Option<i64>) {
        let mut snapshot = Snapshot {
            active,
            more_history: true,
            more_chats: true,
            chats: (1..=2)
                .map(|id| Chat {
                    id,
                    title: format!("Chat {id}").into(),
                    preview: "Hello".into(),
                    unread: 1,
                    can_send: true,
                    can_document: true,
                    can_photo: true,
                    ..Chat::default()
                })
                .collect(),
            ..Snapshot::default()
        };
        if active.is_some() {
            snapshot.messages.push(Message {
                id: 11,
                sender: "Sam".into(),
                text: "Hello 🌎".into(),
                attachment: Some(Attachment {
                    label: "file.txt".into(),
                    file_name: Some("notes.txt".into()),
                    mime_type: Some("text/plain".into()),
                    dimensions: None,
                    file_id: 1,
                    size: 42,
                    status: Transfer::Available,
                    saved_path: None,
                    local_path: None,
                }),
                ..Message::default()
            });
            snapshot.messages.push(Message {
                id: 12,
                outgoing: true,
                text: "Thanks!".into(),
                ..Message::default()
            });
        }
        rt.update(move |s, tx| s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx));
        frame(rt);
    }

    fn ready(dark: bool, size: (f32, f32)) -> (Runtime<Login>, Receiver<Command>) {
        let (tx, rx) = mpsc::channel();
        let mut s = Login::new(tx);
        s.connect();
        assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
        s.receive(Event::Ready);
        let mut rt = Runtime::new(s, view, size, Env::new(dark, 2.0));
        rt.enable_key_warnings();
        frame(&mut rt);
        event(&mut rt, None);
        (rt, rx)
    }

    #[test]
    fn keyboard_open_send_once_and_logout_clear_live_state() {
        for dark in [false, true] {
            for size in [(1000.0, 700.0), (480.0, 640.0)] {
                let (mut rt, rx) = ready(dark, size);
                key(&mut rt, Key::Down);
                key(&mut rt, Key::Enter);
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Open(2)))
                ));
                event(&mut rt, Some(2));
                key(&mut rt, Key::Text("Hello".into()));
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Typing(2)))
                ));
                let mut newline = KeyEvent::from(Key::Enter);
                newline.mods.shift = true;
                rt.key(newline);
                frame(&mut rt);
                assert_eq!(rt.state.inbox().unwrap().draft.text, "Hello\n");
                key(&mut rt, Key::Enter);
                key(&mut rt, Key::Enter);
                assert!(
                    matches!(rx.try_recv(), Ok(Command::Messaging(Request::Send {chat:2, text})) if text == "Hello\n")
                );
                assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
                key(&mut rt, Key::Text("discard".into()));
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Typing(2)))
                ));
                if size.0 < 720.0 {
                    rt.click("Chats");
                    assert!(matches!(
                        rx.try_recv(),
                        Ok(Command::Messaging(Request::SaveDraft { chat: 2, thread_id: 0, text })) if text == "discard"
                    ));
                    assert!(matches!(
                        rx.try_recv(),
                        Ok(Command::Messaging(Request::Close))
                    ));
                }
                rt.click("Account");
                rt.click("Log out");
                assert!(matches!(rx.try_recv(), Ok(Command::Logout)));
                event(&mut rt, Some(2));
                assert!(rt.state.inbox().is_none());
                assert!(rt.find("draft-2").is_none());
            }
        }
    }

    #[test]
    fn pointer_pages_read_download_and_attachment_confirmation() {
        for dark in [false, true] {
            for size in [(1000.0, 700.0), (480.0, 640.0)] {
                let (mut rt, rx) = ready(dark, size);
                rt.click("Account");
                rt.click("Notifications: off");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Notifications(true)))
                ));
                key(&mut rt, Key::Escape);
                rt.click("Load more chats");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::MoreChats))
                ));
                rt.click("chat-1");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Open(1)))
                ));
                event(&mut rt, Some(1));
                rt.click("Older");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Older(1)))
                ));
                rt.click("Latest");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Latest(1)))
                ));
                rt.window_focus(false);
                frame(&mut rt);
                assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
                rt.update(|s, tx| s.read_visible(2, tx));
                frame(&mut rt);
                assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
                rt.window_focus(true);
                frame(&mut rt);
                assert!(
                    matches!(rx.try_recv(), Ok(Command::Messaging(Request::Read{chat:1,ids})) if ids == [11])
                );
                rt.click("download-1-11");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Download {
                        chat: 1,
                        message: 11
                    }))
                ));
                rt.click("draft-1");
                key(&mut rt, Key::Text("only here".into()));
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Typing(1)))
                ));
                if size.0 < 720.0 {
                    rt.click("Chats");
                    frame(&mut rt);
                    assert!(matches!(
                        rx.try_recv(),
                        Ok(Command::Messaging(Request::SaveDraft { chat: 1, thread_id: 0, text })) if text == "only here"
                    ));
                    assert!(matches!(
                        rx.try_recv(),
                        Ok(Command::Messaging(Request::Close))
                    ));
                }
                rt.click("chat-2");
                if size.0 >= 720.0 {
                    assert!(matches!(
                        rx.try_recv(),
                        Ok(Command::Messaging(Request::SaveDraft { chat: 1, thread_id: 0, text })) if text == "only here"
                    ));
                }
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Open(2)))
                ));
                event(&mut rt, Some(2));
                assert!(rt.state.inbox().unwrap().draft.text.is_empty());
                assert_eq!(rt.state.inbox().unwrap().drafts[&1].text, "only here");
                rt.update(|s, _| {
                    let Step::Ready(i) = &mut s.step else {
                        panic!()
                    };
                    i.file = Some(FileChoice {
                        path: "sample.jpg".into(),
                        bytes: 1024,
                        photo: true,
                    });
                });
                frame(&mut rt);
                assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
                rt.update(|s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.draft.text = "Nice photo".into();
                    }
                });
                rt.click("Send photo");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Attach {
                        chat: 2,
                        photo: true,
                        ref caption,
                        ..
                    })) if caption == "Nice photo"
                ));
                assert!(rt.state.inbox().unwrap().draft.text.is_empty());
                rt.update(|s, tx| s.attach(2, true, tx));
                assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn pending_and_failed_open_keep_selected_chat_identity() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        assert!(rt.find("title").is_some());
        assert!(rt.find("opening").is_some());

        rt.update(|s, _| {
            let Step::Ready(i) = &mut s.step else {
                panic!()
            };
            i.snapshot.notice = Some("Synthetic open failure.");
        });
        frame(&mut rt);
        assert!(rt.find("title").is_some());
        assert!(rt.find("opening").is_some());
    }

    #[test]
    fn chat_accessible_label_includes_sanitized_preview_and_typing_state() {
        let chat = Chat {
            title: "A\u{202e}lice".into(),
            preview: "Hello\u{0000} there".into(),
            unread: 3,
            ..Chat::default()
        };
        assert_eq!(
            chat_accessible_label(&chat),
            "A�lice, 3 unread, Hello� there"
        );
        let typing = Chat {
            typing: true,
            ..chat
        };
        assert_eq!(chat_accessible_label(&typing), "A�lice, 3 unread, Typing…");
    }

    #[test]
    fn opening_status_distinguishes_pending_from_failure() {
        assert_eq!(opening_status(false), "Opening chat…");
        assert_eq!(opening_status(true), "Couldn’t open this chat.");
    }

    #[test]
    fn account_escape_and_resize_preserve_draft() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("Account");
        assert!(rt.find("Log out").is_some());
        key(&mut rt, Key::Escape);
        assert!(rt.find("Log out").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Account"))
        );
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        key(&mut rt, Key::Text("Local draft 🌿".into()));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Typing(1)))
        ));
        for size in [(420.0, 480.0), (720.0, 700.0), (1000.0, 700.0)] {
            rt.set_viewport(size, 2.0);
            frame(&mut rt);
            assert_eq!(rt.state.inbox().unwrap().draft.text, "Local draft 🌿");
            assert!(rt.find("draft-1").is_some());
            assert_eq!(rt.find("sidebar").is_some(), size.0 >= 720.0);
        }
        rt.set_system_text_scale(1.5);
        rt.set_viewport((420.0, 480.0), 2.0);
        frame(&mut rt);
        rt.update(|s, tx| {
            let Step::Ready(i) = &mut s.step else {
                panic!()
            };
            i.draft.ime(&rune::Ime::Preedit("文".into(), None, vec![]));
            s.submit_message(1, tx);
        });
        assert_eq!(rt.state.inbox().unwrap().draft.text, "Local draft 🌿");
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn attachment_only_composer_keeps_picker_error_visible() {
        for dark in [false, true] {
            let (mut rt, rx) = ready(dark, (420.0, 480.0));
            rt.click("chat-1");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(1)))
            ));
            event(&mut rt, Some(1));
            rt.update(|s, _| {
                let Step::Ready(i) = &mut s.step else {
                    panic!()
                };
                i.snapshot.chats[0].can_send = false;
                i.error = Some("Couldn’t open the file picker.");
                i.draft.text = "Do not send".into();
            });
            frame(&mut rt);
            assert!(rt.find("Attach").is_some());
            assert!(rt.find("Send").is_none());
            assert!(
                rt.accessibility_tree()
                    .nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Couldn’t open the file picker."))
            );
            rt.update(|s, tx| s.submit_message(1, tx));
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            assert_eq!(rt.state.inbox().unwrap().draft.text, "Do not send");
        }
    }

    #[test]
    fn enlarged_account_and_five_line_draft_keep_actions_in_view() {
        for dark in [false, true] {
            let (mut rt, rx) = ready(dark, (420.0, 480.0));
            rt.set_system_text_scale(1.5);
            rt.update(|s, _| {
                let Step::Ready(i) = &mut s.step else {
                    panic!()
                };
                i.snapshot.notifications = true;
            });
            frame(&mut rt);
            rt.click("Account");
            frame(&mut rt);
            rt.settle_all();
            frame(&mut rt);
            for control in ["Account", "Notifications: on", "Log out"] {
                let (x, y) = rt.find(control).unwrap();
                assert!(
                    (0.0..420.0).contains(&x) && (0.0..480.0).contains(&y),
                    "{control} center must be visible: {x}, {y}"
                );
            }
            key(&mut rt, Key::Escape);
            rt.click("chat-1");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(1)))
            ));
            event(&mut rt, Some(1));
            rt.update(|s, _| {
                let Step::Ready(i) = &mut s.step else {
                    panic!()
                };
                i.draft.text =
                    "First line\nSecond line\nThird line\nFourth line\nFifth line".into();
            });
            frame(&mut rt);
            rt.settle_all();
            frame(&mut rt);
            let (_, input_y) = rt.find("draft-1").unwrap();
            for control in ["Attach", "Send"] {
                let (x, y) = rt.find(control).unwrap();
                assert!((0.0..420.0).contains(&x) && (input_y..480.0).contains(&y));
            }
            assert_eq!(rt.state.inbox().unwrap().draft.text.lines().count(), 5);
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        }
    }

    // Explicit opt-in: this only constructs local state and a fake command channel.
    // No auth worker, picker handle, notification service or account storage exists.
    #[test]
    #[ignore = "requires cached Rune headless tooling and TELERUSH_VISUAL_DIR"]
    fn synthetic_visual_capture() {
        let dir = std::path::PathBuf::from(
            std::env::var("TELERUSH_VISUAL_DIR").expect("output directory"),
        );
        std::fs::create_dir_all(&dir).unwrap();
        for dark in [false, true] {
            for (width, height) in [(1000, 700), (480, 640), (420, 480)] {
                for scene in [
                    "conversation",
                    "attachment",
                    "error",
                    "large-text",
                    "account-expanded",
                    "five-line-draft",
                    "attachment-only-error",
                ] {
                    let (mut rt, _rx) = ready(dark, (width as f32, height as f32));
                    rt.click("chat-1");
                    event(&mut rt, Some(1));
                    rt.update(move |s, _| {
                        let Step::Ready(i) = &mut s.step else {
                            panic!()
                        };
                        i.snapshot.chats[0].title =
                            "Synthetic garden planning and weekend notes".into();
                        i.snapshot.messages[0].sender = "Test participant".into();
                        i.snapshot.messages[0].text = format!(
                            "Synthetic fixture 🌿🌎\nhttps://example.invalid/{}\n{}",
                            "long-path".repeat(12),
                            "Local text to check wrapping and reading width. ".repeat(4)
                        )
                        .into();
                        i.snapshot.messages[1].text =
                            "A grouped outgoing reply with a long URL https://example.invalid/outgoing/long-path"
                                .into();
                        i.snapshot.messages[1].pending = scene == "attachment";
                        i.snapshot.messages[1].failed = scene == "error";
                        i.draft.text = "A local draft\nwith a second line".into();
                        if scene == "attachment" {
                            i.file = Some(FileChoice {
                                path: "synthetic-garden.jpg".into(),
                                bytes: 1024,
                                photo: true,
                            });
                        } else if scene == "error" {
                            i.snapshot.notice = Some("Synthetic request failed. Please try again.");
                            i.snapshot.messages[1].failed = true;
                        } else if scene == "account-expanded" {
                            i.selected = None;
                            i.account_open = true;
                            i.snapshot.notifications = true;
                        } else if scene == "five-line-draft" {
                            i.draft.text =
                                "First line\nSecond line\nThird line\nFourth line\nFifth line"
                                    .into();
                        } else if scene == "attachment-only-error" {
                            i.snapshot.chats[0].can_send = false;
                            i.error = Some("Couldn’t open the file picker.");
                        }
                    });
                    let path = dir.join(format!(
                        "{scene}-{width}x{height}-{}.png",
                        if dark { "dark" } else { "light" }
                    ));
                    AppSpec {
                        families: ("system-ui", "ui-monospace"),
                        ..AppSpec::without_init(
                            "Synthetic inbox",
                            (width as f32, height as f32),
                            view,
                        )
                    }
                    .with_state(rt.state)
                    .args(
                        [
                            "--snap",
                            path.to_str().unwrap(),
                            "--scale",
                            "1",
                            "--theme",
                            if dark { "dark" } else { "light" },
                            "--text-scale",
                            if matches!(
                                scene,
                                "large-text" | "account-expanded" | "five-line-draft"
                            ) {
                                "1.5"
                            } else {
                                "1"
                            },
                        ]
                        .map(String::from),
                    )
                    .try_run()
                    .expect("headless capture must succeed");
                    assert!(path.is_file());
                }
            }
        }
    }

    #[test]
    fn format_bytes_formats_exact_and_human_readable_sizes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(42), "42 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(2560), "2.5 KiB");
        assert_eq!(format_bytes(2 * MIB + MIB / 2), "2.5 MiB");
    }

    #[test]
    fn appearance_cycle_preserves_draft_and_focus() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        key(&mut rt, Key::Text("keep this draft".into()));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Typing(1)))
        ));
        rt.click("Account");
        frame(&mut rt);
        assert_eq!(rt.state.config.appearance, Appearance::System);
        for expected in [Appearance::Light, Appearance::Dark, Appearance::System] {
            rt.click("Appearance");
            frame(&mut rt);
            assert_eq!(rt.state.config.appearance, expected);
            assert_eq!(rt.state.inbox().unwrap().draft.text, "keep this draft");
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes.iter().any(|(id, node)| {
                    *id == tree.focus && node.label() == Some(expected.label())
                })
            );
        }
        key(&mut rt, Key::Escape);
        assert!(rt.find("Appearance").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Account"))
        );
        assert_eq!(rt.state.inbox().unwrap().draft.text, "keep this draft");
    }

    #[test]
    fn chat_search_filters_clears_navigates_and_opens_first_match() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                more_chats: true,
                chats: vec![
                    Chat {
                        id: 1,
                        title: "Alpha notes".into(),
                        preview: "Morning check".into(),
                        can_send: true,
                        ..Chat::default()
                    },
                    Chat {
                        id: 2,
                        title: "Garden".into(),
                        preview: "Buy basil seeds".into(),
                        can_send: true,
                        ..Chat::default()
                    },
                    Chat {
                        id: 3,
                        title: "Weekend plans".into(),
                        preview: "Train ticket".into(),
                        can_send: true,
                        ..Chat::default()
                    },
                ],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        // Save a draft in chat 1 before filtering it out.
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| {
            let mut snap = s.inbox().unwrap().snapshot.clone();
            snap.active = Some(1);
            s.receive_with_focus(Event::Inbox(Box::new(snap)), tx);
        });
        frame(&mut rt);
        key(&mut rt, Key::Text("alpha draft".into()));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Typing(1)))
        ));
        // Search by preview substring (case-insensitive).
        rt.click("search-chats");
        assert!(rt.find("Clear search").is_none());
        key(&mut rt, Key::Text("BASIL".into()));
        assert!(rt.find("chat-1").is_none());
        assert!(rt.find("chat-2").is_some());
        assert!(rt.find("chat-3").is_none());
        assert!(rt.find("Clear search").is_some());
        assert!(rt.find("Load more chats").is_some());
        // Down arrow from search focuses first filtered match; Up returns to search.
        key(&mut rt, Key::Down);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes.iter().any(|(id, node)| *id == tree.focus
                && node.label().is_some_and(|l| l.starts_with("Garden")))
        );
        key(&mut rt, Key::Up);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );
        // Return opens first matching chat (guarded against IME composition).
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.search.ime(&rune::Ime::Preedit("b".into(), None, vec![]));
            }
        });
        key(&mut rt, Key::Enter);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.search
                    .ime(&rune::Ime::Preedit(String::new(), None, vec![]));
            }
        });
        key(&mut rt, Key::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::SaveDraft { chat: 1, thread_id: 0, text })) if text == "alpha draft"
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(2)))
        ));
        assert_eq!(rt.state.inbox().unwrap().drafts[&1].text, "alpha draft");
        // Empty search results show polite notice.
        rt.click("search-chats");
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.search.text = "zzzz".into();
            }
        });
        frame(&mut rt);
        assert!(rt.find("chat-1").is_none());
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("No matching chats."))
        );
        // Escape clears non-empty query and keeps focus on search-chats.
        key(&mut rt, Key::Escape);
        assert!(rt.state.inbox().unwrap().search.text.is_empty());
        assert!(rt.find("chat-1").is_some());
        assert!(rt.find("Clear search").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );
        // Clear button clears query and keeps focus on search-chats.
        key(&mut rt, Key::Text("week".into()));
        assert!(rt.find("chat-3").is_some());
        assert!(rt.find("chat-1").is_none());
        rt.click("Clear search");
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().search.text.is_empty());
        assert!(rt.find("chat-1").is_some());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );
    }

    #[test]
    fn in_chat_find_matches_cycles_and_resets_on_escape_and_switch() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        rt.click("Find");
        frame(&mut rt);
        assert!(rt.find("find-in-chat").is_some());
        rt.click("find-in-chat");
        key(&mut rt, Key::Text("file".into()));
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("1 of 1"))
        );
        rt.click("find-in-chat");
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.find.text = "zzzz".into();
                i.find_active = 0;
            }
        });
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("No matches"))
        );
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.find.text = "e".into();
                i.find_active = 0;
            }
        });
        frame(&mut rt);
        rt.click("Find next");
        frame(&mut rt);
        assert!(
            rt.state.inbox().unwrap().find_active > 0
                || rt.state.inbox().unwrap().find_matches(1).len() == 1
        );
        key(&mut rt, Key::Escape);
        assert!(rt.find("find-in-chat").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Find"))
        );
        // Opening Find and switching chats resets find state.
        rt.click("Find");
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().find_open);
        rt.click("chat-2");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(2)))
        ));
        assert!(!rt.state.inbox().unwrap().find_open);
    }

    #[test]
    fn unread_filter_composes_with_search_and_shows_empty_state() {
        let (mut rt, _rx) = ready(false, (1000.0, 700.0));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                chats: vec![
                    Chat {
                        id: 1,
                        title: "Alpha".into(),
                        preview: "Read already".into(),
                        unread: 0,
                        can_send: true,
                        ..Chat::default()
                    },
                    Chat {
                        id: 2,
                        title: "Garden".into(),
                        preview: "New basil".into(),
                        unread: 3,
                        can_send: true,
                        ..Chat::default()
                    },
                ],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("Unread (1)"))
        );
        rt.click("Filter unread");
        frame(&mut rt);
        assert!(rt.find("chat-1").is_none());
        assert!(rt.find("chat-2").is_some());
        rt.click("search-chats");
        key(&mut rt, Key::Text("alpha".into()));
        assert!(rt.find("chat-1").is_none());
        assert!(rt.find("chat-2").is_none());
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("No matching chats."))
        );
        rt.click("Clear search");
        frame(&mut rt);
        assert!(rt.find("chat-2").is_some());
        // Zero unread chats shows "No unread chats."
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                for c in &mut i.snapshot.chats {
                    c.unread = 0;
                }
            }
        });
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("No unread chats."))
        );
    }

    #[test]
    fn failed_outgoing_retry_and_copy_and_char_counter() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                active: Some(1),
                chats: vec![Chat {
                    id: 1,
                    title: "Chat 1".into(),
                    can_send: true,
                    ..Chat::default()
                }],
                messages: vec![Message {
                    id: 99,
                    outgoing: true,
                    failed: true,
                    text: "Try resending".into(),
                    ..Message::default()
                }],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        // Copy is hidden until bubble is selected; Retry stays directly visible.
        assert!(rt.find("copy-1-99").is_none());
        rt.click("bubble-1-99");
        frame(&mut rt);
        rt.click("copy-1-99");
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Copied"))
        );
        rt.click("retry-1-99");
        frame(&mut rt);
        assert!(
            matches!(rx.try_recv(), Ok(Command::Messaging(Request::Send { chat: 1, text })) if text == "Try resending")
        );
        // Character counter appears at >= 3500 chars and limit enforced at > 4096.
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.draft.text = "a".repeat(3500);
            }
        });
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("3500 / 4,096"))
        );
        rt.update(|s, tx| {
            if let Step::Ready(i) = &mut s.step {
                i.draft.text = "a".repeat(4097);
            }
            s.submit_message(1, tx);
        });
        frame(&mut rt);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(
            rt.state.inbox().unwrap().error,
            Some("Shorten the message to 4,096 characters or fewer.")
        );
    }

    #[test]
    fn cmd_k_and_cmd_f_shortcuts_work_wide_and_narrow() {
        for size in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, rx) = ready(false, size);
            rt.click("chat-1");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(1)))
            ));
            event(&mut rt, Some(1));
            // Cmd+F opens and focuses Find in chat.
            let mut cmd_f = KeyEvent::from(Key::Text("f".into()));
            cmd_f.mods.cmd = true;
            rt.update(|s, tx| assert!(s.on_key(&cmd_f, tx)));
            frame(&mut rt);
            assert!(rt.state.inbox().unwrap().find_open);
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some("Find in chat"))
            );
            // Cmd+K focuses search-chats (and returns to sidebar when narrow).
            let mut cmd_k = KeyEvent::from(Key::Text("k".into()));
            cmd_k.mods.cmd = true;
            rt.update(|s, tx| assert!(s.on_key(&cmd_k, tx)));
            frame(&mut rt);
            if size.0 < 720.0 {
                assert!(rt.state.inbox().unwrap().selected.is_none());
            } else {
                assert_eq!(rt.state.inbox().unwrap().selected, Some(1));
            }
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
            );
        }
    }

    #[test]
    fn bubble_selection_reveals_copy_and_escape_clears() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        assert!(rt.find("copy-1-11").is_none());
        rt.click("bubble-1-11");
        frame(&mut rt);
        assert_eq!(rt.state.inbox().unwrap().selected_message, Some(11));
        assert!(rt.find("copy-1-11").is_some());
        key(&mut rt, Key::Escape);
        assert!(rt.state.inbox().unwrap().selected_message.is_none());
        assert!(rt.find("copy-1-11").is_none());
    }

    #[test]
    fn settings_open_close_options_notifications_and_reset() {
        for size in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, rx) = ready(false, size);
            rt.click("Settings");
            frame(&mut rt);
            assert!(rt.state.inbox().unwrap().settings_open);
            assert!(rt.find("settings-pane").is_some());
            rt.click("set-appearance-dark");
            rt.click("set-scale-large");
            rt.click("set-density-compact");
            rt.click("set-send-cmd-return");
            frame(&mut rt);
            assert_eq!(rt.state.config.appearance, Appearance::Dark);
            assert_eq!(rt.state.config.text_scale, TextScale::Large);
            assert_eq!(rt.state.config.density, Density::Compact);
            assert_eq!(rt.state.config.send_shortcut, SendShortcut::CmdReturnSends);
            rt.click("Settings notifications");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Notifications(true)))
            ));
            rt.click("Reset settings");
            frame(&mut rt);
            assert_eq!(rt.state.config.appearance, Appearance::System);
            assert_eq!(rt.state.config.text_scale, TextScale::Default);
            assert_eq!(rt.state.config.density, Density::Comfortable);
            assert_eq!(rt.state.config.send_shortcut, SendShortcut::ReturnSends);
            assert!(
                rt.accessibility_tree()
                    .nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Settings reset to defaults."))
            );
            rt.click("Done");
            frame(&mut rt);
            assert!(!rt.state.inbox().unwrap().settings_open);
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some("Settings"))
            );
            // Cmd+, opens Settings and Escape closes back to Settings button.
            let mut cmd_comma = KeyEvent::from(Key::Text(",".into()));
            cmd_comma.mods.cmd = true;
            rt.update(|s, tx| assert!(s.on_key(&cmd_comma, tx)));
            frame(&mut rt);
            assert!(rt.state.inbox().unwrap().settings_open);
            key(&mut rt, Key::Escape);
            assert!(!rt.state.inbox().unwrap().settings_open);
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some("Settings"))
            );
        }
    }

    #[test]
    fn cmd_return_send_mode_inserts_newline_and_sends_on_cmd_enter() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("Settings");
        frame(&mut rt);
        rt.click("set-send-cmd-return");
        rt.click("Done");
        frame(&mut rt);
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        key(&mut rt, Key::Text("Line 1".into()));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Typing(1)))
        ));
        // Plain Return inserts newline and does NOT send.
        key(&mut rt, Key::Enter);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(rt.state.inbox().unwrap().draft.text, "Line 1\n");
        // Cmd+Return sends.
        let mut cmd_enter = KeyEvent::from(Key::Enter);
        cmd_enter.mods.cmd = true;
        rt.key(cmd_enter);
        frame(&mut rt);
        assert!(
            matches!(rx.try_recv(), Ok(Command::Messaging(Request::Send { chat: 1, text })) if text == "Line 1\n")
        );
    }

    #[test]
    fn date_formatting_handles_today_yesterday_and_dates() {
        let now = 1_700_050_000; // Nov 15, 2023 UTC
        let same_day = now - 60;
        let yesterday = now - 86_400;
        let earlier = now - 10 * 86_400;
        assert_eq!(
            format_sidebar_date(same_day, now),
            format_time_hhmm(same_day)
        );
        assert_eq!(format_sidebar_date(yesterday, now), "Yesterday");
        assert!(format_sidebar_date(earlier, now).starts_with("Nov "));
        assert_eq!(format_divider_date(same_day, now), "Today");
        assert_eq!(format_divider_date(yesterday, now), "Yesterday");
        assert!(format_divider_date(earlier, now).contains("2023"));
    }

    #[test]
    fn metadata_dividers_read_status_and_muted_indicator() {
        let now = now_unix();
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                active: Some(1),
                chats: vec![Chat {
                    id: 1,
                    title: "Chat 1".into(),
                    preview: "Hello".into(),
                    last_date: now,
                    muted: true,
                    last_outgoing: true,
                    last_read: true,
                    can_send: true,
                    ..Chat::default()
                }],
                messages: vec![
                    Message {
                        id: 1,
                        sender: "Sam".into(),
                        text: "Yesterday msg".into(),
                        date: now - 86_400,
                        ..Message::default()
                    },
                    Message {
                        id: 2,
                        sender: "You".into(),
                        text: "Today read".into(),
                        date: now,
                        edited: true,
                        outgoing: true,
                        read: true,
                        ..Message::default()
                    },
                ],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        assert!(rt.find("muted").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, n)| {
            n.label()
                .is_some_and(|l| l.contains("Muted") && l.contains("Read"))
        }));
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Yesterday"))
        );
        assert!(tree.nodes.iter().any(|(_, n)| n.value() == Some("Today")));
        assert!(tree.nodes.iter().any(|(_, n)| {
            n.label()
                .is_some_and(|l| l.contains("Edited") && l.contains("✓✓ Read"))
        }));
    }

    #[test]
    fn attachment_viewer_displays_temp_text_file_and_closes_to_opener() {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("telerush-viewer-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&dir).unwrap();
        let txt_path = dir.join("sample.txt");
        std::fs::write(&txt_path, "Hello from temp attachment!").unwrap();
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        let txt_clone = txt_path.clone();
        rt.update(move |s, tx| {
            let snapshot = Snapshot {
                active: Some(1),
                chats: vec![Chat {
                    id: 1,
                    title: "Chat 1".into(),
                    can_send: true,
                    ..Chat::default()
                }],
                messages: vec![Message {
                    id: 55,
                    sender: "Sam".into(),
                    text: "See file".into(),
                    attachment: Some(Attachment {
                        label: "Document".into(),
                        file_name: Some("sample.txt".into()),
                        mime_type: Some("text/plain".into()),
                        dimensions: None,
                        file_id: 42,
                        size: 27,
                        status: Transfer::Saved,
                        saved_path: Some(txt_clone),
                        local_path: None,
                    }),
                    ..Message::default()
                }],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        rt.click("view-1-55");
        frame(&mut rt);
        assert!(rt.find("attachment-viewer").is_some());
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Hello from temp attachment!"))
        );
        rt.click("Copy attachment text");
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Copied"))
        );
        key(&mut rt, Key::Escape);
        assert!(rt.find("attachment-viewer").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("View attachment"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sidebar_folders_sort_pin_drafts_monograms_and_width() {
        assert_eq!(initials("Garden Planning"), "GP");
        assert_eq!(initials("Alice"), "A");
        assert_eq!(initials("..."), "#");
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                chats: vec![
                    Chat {
                        id: 1,
                        title: "Zebra Club".into(),
                        preview: "Last msg".into(),
                        unread: 0,
                        can_send: true,
                        ..Chat::default()
                    },
                    Chat {
                        id: 2,
                        title: "Alpha Notes".into(),
                        preview: "Muted chat".into(),
                        unread: 5,
                        muted: true,
                        can_send: true,
                        ..Chat::default()
                    },
                    Chat {
                        id: 3,
                        title: "Middle Room".into(),
                        preview: "Hello".into(),
                        unread: 2,
                        can_send: true,
                        ..Chat::default()
                    },
                ],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        // Save draft on chat 1 and pin chat 1.
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| {
            let mut snap = s.inbox().unwrap().snapshot.clone();
            snap.active = Some(1);
            s.receive_with_focus(Event::Inbox(Box::new(snap)), tx);
        });
        frame(&mut rt);
        key(&mut rt, Key::Text("draft note".into()));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Typing(1)))
        ));
        rt.click("Pin chat");
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().pinned.contains(&1));
        assert!(rt.find("pinned").is_some());
        // Sort cycles Recent -> UnreadFirst -> NameAsc with pinned chat 1 kept on top.
        rt.click("Sort chats");
        frame(&mut rt);
        let order_unread: Vec<i64> = rt
            .state
            .inbox()
            .unwrap()
            .filtered_chat_indices()
            .into_iter()
            .map(|idx| rt.state.inbox().unwrap().snapshot.chats[idx].id)
            .collect();
        assert_eq!(order_unread, [1, 2, 3]);
        rt.click("Sort chats");
        frame(&mut rt);
        let order_name: Vec<i64> = rt
            .state
            .inbox()
            .unwrap()
            .filtered_chat_indices()
            .into_iter()
            .map(|idx| rt.state.inbox().unwrap().snapshot.chats[idx].id)
            .collect();
        assert_eq!(order_name, [1, 2, 3]);
        // Folder filters compose cleanly.
        rt.click("Filter drafts");
        frame(&mut rt);
        assert!(rt.find("chat-1").is_some());
        assert!(rt.find("chat-2").is_none());
        assert!(rt.find("Reset filters").is_some());
        rt.click("Filter muted");
        frame(&mut rt);
        assert!(rt.find("chat-2").is_some());
        assert!(rt.find("chat-1").is_none());
        rt.click("Filter pinned");
        frame(&mut rt);
        assert!(rt.find("chat-1").is_some());
        assert!(rt.find("chat-2").is_none());
        // Reset restores All folder and clears search.
        rt.click("Reset filters");
        frame(&mut rt);
        assert_eq!(rt.state.inbox().unwrap().folder, Folder::All);
        assert!(rt.find("chat-1").is_some());
        assert!(rt.find("chat-2").is_some());
        // Sidebar width setting updates and resets to Standard.
        rt.click("Settings");
        frame(&mut rt);
        rt.click("set-sidebar-wide");
        frame(&mut rt);
        assert_eq!(rt.state.config.sidebar_width, SidebarWidth::Wide);
        assert_eq!(rt.state.config.sidebar_width.width(), 340.0);
        rt.click("set-sidebar-compact");
        frame(&mut rt);
        assert_eq!(rt.state.config.sidebar_width, SidebarWidth::Compact);
        assert_eq!(rt.state.config.sidebar_width.width(), 240.0);
        rt.click("Reset settings");
        frame(&mut rt);
        assert_eq!(rt.state.config.sidebar_width, SidebarWidth::Standard);
        assert_eq!(rt.state.config.sidebar_width.width(), 280.0);
    }

    #[test]
    fn rich_blocks_parse_urls_inline_code_and_fences() {
        let blocks = parse_rich_blocks(
            "See https://example.com/docs. Run `cargo test`.\n```rust\nlet x = 1;\n```",
        );
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0],
            RichBlock::Paragraph(vec![
                InlineSpan::Plain("See ".into()),
                InlineSpan::Link("https://example.com/docs".into()),
                InlineSpan::Plain(". Run ".into()),
                InlineSpan::Code("cargo test".into()),
                InlineSpan::Plain(".".into()),
            ])
        );
        assert_eq!(blocks[1], RichBlock::CodeBlock("let x = 1;".into()));
    }

    #[test]
    fn edit_delete_jump_latest_and_url_confirm() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                active: Some(1),
                detached: true,
                chats: vec![Chat {
                    id: 1,
                    title: "Chat 1".into(),
                    can_send: true,
                    ..Chat::default()
                }],
                messages: vec![Message {
                    id: 21,
                    sender: "You".into(),
                    outgoing: true,
                    text: "Original text".into(),
                    ..Message::default()
                }],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);
        // Jump to latest visible while detached.
        assert!(rt.find("jump-latest").is_some());
        rt.click("Jump to latest");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Latest(1)))
        ));
        // Select outgoing message -> Edit loads into composer -> Enter sends Request::Edit.
        rt.click("bubble-1-21");
        frame(&mut rt);
        rt.click("edit-1-21");
        frame(&mut rt);
        assert!(rt.find("editing-banner").is_some());
        assert_eq!(rt.state.inbox().unwrap().draft.text, "Original text");
        rt.update(|s, tx| {
            if let Step::Ready(i) = &mut s.step {
                i.draft.text = "Edited text".into();
            }
            s.submit_message(1, tx);
        });
        frame(&mut rt);
        assert!(
            matches!(rx.try_recv(), Ok(Command::Messaging(Request::Edit { chat: 1, message: 21, text })) if text == "Edited text")
        );
        assert!(rt.find("editing-banner").is_none());
        // Delete shows inline confirm -> Confirm sends Request::Delete.
        rt.click("delete-1-21");
        frame(&mut rt);
        assert!(rt.find("delete-confirm").is_some());
        rt.click("Confirm delete");
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Delete {
                chat: 1,
                message: 21
            }))
        ));
        // URL confirm opens and Escape closes without launching browser.
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.confirm_url = Some("https://example.invalid/safe".into());
            }
        });
        frame(&mut rt);
        assert!(rt.find("url-confirm").is_some());
        key(&mut rt, Key::Escape);
        assert!(rt.find("url-confirm").is_none());
    }

    #[test]
    fn info_panel_shared_files_and_drop_files() {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("telerush-drop-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&dir).unwrap();
        let file_path = dir.join("dropped.txt");
        std::fs::write(&file_path, "Dropped sample").unwrap();

        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        // Info drawer opens, shows shared file, and closes back to Info button.
        rt.click("Info");
        frame(&mut rt);
        assert!(rt.find("info-panel").is_some());
        assert!(rt.find("info-dl-1-11").is_some());
        key(&mut rt, Key::Escape);
        assert!(rt.find("info-panel").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Info"))
        );
        // Drop file validates and opens confirmation banner (never auto-sends).
        rt.update(|s, tx| s.drop_files(1, &[file_path], tx));
        frame(&mut rt);
        assert!(rt.find("confirm").is_some());
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn diagnostics_panel_opens_refreshes_and_closes_on_escape() {
        for size in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, _rx) = ready(false, size);
            rt.update(|s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.diagnostics.set_system_info(diagnostics::SystemInfo {
                        cores: 8,
                        total_ram_bytes: Some(16 * 1024 * 1024 * 1024),
                        disk_used_bytes: Some(200 * 1024 * 1024 * 1024),
                        disk_total_bytes: Some(500 * 1024 * 1024 * 1024),
                    });
                    i.diagnostics.record_sample(diagnostics::Sample {
                        cpu_pct: 4.5,
                        rss_kib: 64 * 1024,
                        footprint_bytes: Some(50 * 1024 * 1024),
                    });
                    i.diagnostics.record_sample(diagnostics::Sample {
                        cpu_pct: 8.2,
                        rss_kib: 72 * 1024,
                        footprint_bytes: Some(58 * 1024 * 1024),
                    });
                }
            });
            rt.click("Diagnostics");
            frame(&mut rt);
            assert!(rt.state.inbox().unwrap().diagnostics_open);
            assert!(rt.find("diagnostics-pane").is_some());
            assert!(rt.find("diag-cpu-card").is_some());
            assert!(rt.find("diag-mem-card").is_some());
            assert!(rt.find("diag-disk-card").is_some());
            assert!(rt.find("diag-table").is_some());
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Physical footprint"))
            );
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Resident (RSS)"))
            );
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Live (2s)"))
            );
            rt.click("Toggle diagnostics live");
            frame(&mut rt);
            assert!(rt.state.inbox().unwrap().diagnostics_paused);
            assert!(
                rt.accessibility_tree()
                    .nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Paused"))
            );
            rt.click("Toggle diagnostics live");
            frame(&mut rt);
            assert!(!rt.state.inbox().unwrap().diagnostics_paused);
            assert!(
                rt.accessibility_tree()
                    .nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Live (2s)"))
            );
            rt.click("Refresh diagnostics");
            frame(&mut rt);
            assert!(
                rt.accessibility_tree()
                    .nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some("Diagnostics updated."))
            );
            key(&mut rt, Key::Escape);
            assert!(!rt.state.inbox().unwrap().diagnostics_open);
            let tree = rt.accessibility_tree();
            assert!(tree.nodes.iter().any(|(id, node)| {
                *id == tree.focus && node.label() == Some("Resources and Diagnostics")
            }));
            // Cmd+Shift+D toggles Diagnostics open and closed.
            let mut shortcut = KeyEvent::from(Key::Text("D".into()));
            shortcut.mods.cmd = true;
            shortcut.mods.shift = true;
            rt.update(|s, tx| assert!(s.on_key(&shortcut, tx)));
            frame(&mut rt);
            assert!(rt.state.inbox().unwrap().diagnostics_open);
            rt.update(|s, tx| assert!(s.on_key(&shortcut, tx)));
            frame(&mut rt);
            assert!(!rt.state.inbox().unwrap().diagnostics_open);
        }
    }

    #[test]
    fn folder_rail_shortcuts_and_alt_chat_step() {
        for size in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, rx) = ready(false, size);
            assert!(rt.find("folder-rail").is_some());
            assert!(rt.find("summary-count").is_some());
            // Cmd+1..5 switches folders.
            for (digit, expected) in [
                ("2", Folder::Unread),
                ("3", Folder::Pinned),
                ("4", Folder::Drafts),
                ("5", Folder::Muted),
                ("1", Folder::All),
            ] {
                let mut ev = KeyEvent::from(Key::Text(digit.into()));
                ev.mods.cmd = true;
                rt.update(|s, tx| assert!(s.on_key(&ev, tx)));
                frame(&mut rt);
                assert_eq!(rt.state.inbox().unwrap().folder, expected);
            }
            // Alt+Down opens first chat, Alt+Down steps to second, Alt+Up returns to first.
            let mut alt_down = KeyEvent::from(Key::Down);
            alt_down.mods.alt = true;
            let mut alt_up = KeyEvent::from(Key::Up);
            alt_up.mods.alt = true;
            rt.update(|s, tx| assert!(s.on_key(&alt_down, tx)));
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(1)))
            ));
            rt.update(|s, tx| assert!(s.on_key(&alt_down, tx)));
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(2)))
            ));
            rt.update(|s, tx| assert!(s.on_key(&alt_up, tx)));
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(1)))
            ));
        }
    }

    #[test]
    fn bubbles_wrap_long_text_and_inline_links_within_max_width() {
        for (width, height) in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, _rx) = ready(false, (width, height));
            rt.click("chat-1");
            event(&mut rt, Some(1));
            rt.update(|s, _| {
                let Step::Ready(i) = &mut s.step else {
                    panic!("expected ready inbox");
                };
                i.snapshot.messages = vec![
                    Message {
                        id: 101,
                        sender: "Test participant".into(),
                        outgoing: false,
                        text: "Agent butuh public key dari hub. Konfigurasi di /etc/beszel-agent.conf (EnvironmentFile). Isi file tersebut perlu KEY atau KEY_FILE + HUB_URL (jika hub remote).".into(),
                        entities: Vec::new(),
                        reply_to: None,
                        reactions: Vec::new(),
                        rich_media: None,
                        pending: false,
                        failed: false,
                        attachment: None,
                        date: 0,
                        edited: false,
                        read: false,
                    },
                    Message {
                        id: 102,
                        sender: "Test participant".into(),
                        outgoing: false,
                        text: "• Hub URL (misal http://hub-ip:8090)\nhttps://example.invalid/"
                            .to_owned()
                            .chars()
                            .chain("very-long-segment-".repeat(8).chars())
                            .collect::<String>()
                            .into(),
                        entities: Vec::new(),
                        reply_to: None,
                        reactions: Vec::new(),
                        rich_media: None,
                        pending: false,
                        failed: false,
                        attachment: None,
                        date: 0,
                        edited: false,
                        read: false,
                    },
                    Message {
                        id: 103,
                        sender: "You".into(),
                        outgoing: true,
                        text: "Hi".into(),
                        entities: Vec::new(),
                        reply_to: None,
                        reactions: Vec::new(),
                        rich_media: None,
                        pending: false,
                        failed: false,
                        attachment: None,
                        date: 0,
                        edited: false,
                        read: true,
                    },
                ];
            });
            frame(&mut rt);

            let max_expected = if width >= 720.0 { 560.0 + 0.5 } else { width };
            for id in [101, 102] {
                let (bubble, _) = rt
                    .presented(&format!("bubble-1-{id}"))
                    .unwrap_or_else(|| panic!("missing bubble-1-{id} at {width}x{height}"));
                let (body, _) = rt
                    .presented(&format!("bubble-1-{id}/body"))
                    .unwrap_or_else(|| {
                        panic!("missing body for bubble-1-{id} at {width}x{height}")
                    });
                assert!(
                    bubble[2] <= max_expected,
                    "bubble-1-{id} width {} exceeded {} at {width}x{height}",
                    bubble[2],
                    max_expected
                );
                assert!(
                    body[0] + body[2] <= bubble[0] + bubble[2] + 0.5,
                    "bubble-1-{id} body right edge {} exceeded bubble right edge {} at {width}x{height}",
                    body[0] + body[2],
                    bubble[0] + bubble[2]
                );
                assert!(
                    body[3] > 30.0,
                    "bubble-1-{id} body height {} did not wrap at {width}x{height}",
                    body[3]
                );
            }

            let (short_bubble, _) = rt
                .presented("bubble-1-103")
                .expect("missing short outgoing bubble");
            assert!(
                short_bubble[2] < 200.0,
                "short bubble stretched to {} at {width}x{height}",
                short_bubble[2]
            );

            // Clicking the inline URL opens the confirmation view.
            rt.click("http://hub-ip:8090");
            frame(&mut rt);
            assert_eq!(
                rt.state.inbox().unwrap().confirm_url.as_deref(),
                Some("http://hub-ip:8090")
            );
            let (confirm_val, _) = rt
                .presented("url-confirm-value")
                .expect("missing url-confirm-value");
            assert!(
                confirm_val[0] + confirm_val[2] <= width + 0.5,
                "url-confirm-value right edge {} exceeded viewport width {width}",
                confirm_val[0] + confirm_val[2]
            );

            // An unbroken long URL in url-confirm also wraps within the viewport.
            let long_url = format!("https://example.invalid/{}", "long-token-".repeat(12));
            rt.update(move |s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.confirm_url = Some(long_url.clone());
                }
            });
            frame(&mut rt);
            let (confirm_long, _) = rt
                .presented("url-confirm-value")
                .expect("missing long url-confirm-value");
            assert!(
                confirm_long[0] + confirm_long[2] <= width + 0.5,
                "long url-confirm-value right edge {} exceeded viewport width {width}",
                confirm_long[0] + confirm_long[2]
            );
        }
    }

    #[test]
    fn versions_change_on_inplace_message_and_chat_updates() {
        let (mut rt, _rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));

        let inbox = rt.state.inbox().unwrap();
        let m_before = messages_version(&inbox.snapshot.messages);
        let c_before = chats_version(inbox, &[0]);

        rt.update(|s, _| {
            let Step::Ready(i) = &mut s.step else {
                panic!("expected ready inbox");
            };
            i.snapshot.messages[0].text = "Edited body text".into();
            i.snapshot.messages[0].edited = true;
            i.snapshot.messages[0].read = true;
            i.snapshot.chats[0].preview = "Edited body text".into();
        });
        frame(&mut rt);

        let inbox = rt.state.inbox().unwrap();
        assert_ne!(m_before, messages_version(&inbox.snapshot.messages));
        assert_ne!(c_before, chats_version(inbox, &[0]));
    }

    #[test]
    fn community_forum_topics_navigation_draft_isolation_and_readonly_channel() {
        for (width, height) in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, rx) = ready(false, (width, height));
            rt.update(|s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.snapshot.chats = vec![
                        Chat {
                            id: 10,
                            title: "TeleRush Community".into(),
                            kind: ChatKind::Forum,
                            is_forum: true,
                            member_count: 140,
                            can_send: true,
                            ..Default::default()
                        },
                        Chat {
                            id: 20,
                            title: "TeleRush Broadcast".into(),
                            kind: ChatKind::Channel,
                            member_count: 500,
                            can_send: false,
                            ..Default::default()
                        },
                    ];
                }
            });
            frame(&mut rt);

            // Open community -> shows topics list.
            rt.click("chat-10");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(10)))
            ));
            rt.update(|s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.snapshot.active = Some(10);
                    i.snapshot.topics = vec![
                        ForumTopic {
                            thread_id: 1,
                            name: "General".into(),
                            is_general: true,
                            unread: 2,
                            preview: "Welcome".into(),
                            ..Default::default()
                        },
                        ForumTopic {
                            thread_id: 2,
                            name: "Design".into(),
                            preview: "Spacing".into(),
                            ..Default::default()
                        },
                        ForumTopic {
                            thread_id: 3,
                            name: "Rules".into(),
                            closed: true,
                            preview: "Read only".into(),
                            ..Default::default()
                        },
                    ];
                }
            });
            frame(&mut rt);
            assert!(rt.find("topics-list").is_some());
            assert!(rt.find("topic-10-1").is_some());

            // Open topic 1, type draft, return to topics, open topic 2 -> draft isolated.
            rt.click("topic-10-1");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::OpenTopic {
                    chat: 10,
                    thread_id: 1
                }))
            ));
            frame(&mut rt);
            assert!(rt.find("topic-header").is_some());
            rt.update(|s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.draft.text = "Draft in General".into();
                }
            });
            rt.click("back-to-topics");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::CloseTopic(10)))
            ));
            frame(&mut rt);
            assert!(rt.find("topics-list").is_some());
            assert_eq!(
                rt.state.inbox().unwrap().topic_drafts[&(10, 1)].text,
                "Draft in General"
            );

            // Closed topic shows read-only notice.
            rt.click("topic-10-3");
            frame(&mut rt);
            assert!(rt.find("read-only").is_some());
            assert!(rt.find("Send").is_none());

            // Channel shows read-only banner.
            rt.update(|s, tx| s.select(Some(20), tx));
            rt.update(|s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.snapshot.active = Some(20);
                    i.snapshot.active_topic = None;
                }
            });
            frame(&mut rt);
            assert!(rt.find("read-only").is_some());
            assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
        }
    }

    #[test]
    fn sidebar_chat_right_click_context_menu() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        let (x, y) = rt.find("chat-1").expect("missing chat-1");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some());
        rt.resolve_popup(Some("pin")).unwrap();
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().pinned.contains(&1));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::SetPinned {
                chat: 1,
                pinned: true
            }))
        ));

        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("mute")).unwrap();
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().snapshot.chats[0].muted);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::SetMuted {
                chat: 1,
                muted: true
            }))
        ));

        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("unread")).unwrap();
        frame(&mut rt);
        assert_eq!(rt.state.inbox().unwrap().snapshot.chats[0].unread, 0);
        assert!(!rt.state.inbox().unwrap().snapshot.chats[0].marked_unread);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::SetUnread {
                chat: 1,
                unread: false
            }))
        ));

        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("unread")).unwrap();
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().snapshot.chats[0].marked_unread);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::SetUnread {
                chat: 1,
                unread: true
            }))
        ));

        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                let mut d = TextEdit::default();
                d.text = "Temp draft".into();
                i.drafts.insert(1, d);
            }
        });
        frame(&mut rt);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some());
        rt.resolve_popup(Some("clear-draft")).unwrap();
        frame(&mut rt);
        assert!(!rt.state.inbox().unwrap().has_draft(1));

        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("info")).unwrap();
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().info_open);
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn live_inbox_reply_quote_and_cancel_flow() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        frame(&mut rt);

        rt.click("bubble-1-11");
        frame(&mut rt);
        rt.click("reply-1-11");
        frame(&mut rt);
        assert!(rt.find("replying-banner").is_some());
        rt.click("cancel-reply");
        frame(&mut rt);
        assert!(rt.find("replying-banner").is_none());

        rt.click("bubble-1-11");
        frame(&mut rt);
        rt.click("reply-1-11");
        frame(&mut rt);
        rt.update(|s, tx| {
            if let Step::Ready(i) = &mut s.step {
                i.draft.text = "Replying here".into();
            }
            s.submit_message(1, tx);
        });
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Reply {
                chat: 1,
                reply_to: 11,
                ref text
            })) if text == "Replying here"
        ));
        assert!(rt.state.inbox().unwrap().replying_to.is_none());
    }

    #[test]
    fn bubble_right_click_context_menu() {
        let (mut rt, _rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        frame(&mut rt);

        let (x, y) = rt.find("bubble-1-11").expect("missing bubble-1-11");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some());
        rt.resolve_popup(Some("reply")).unwrap();
        frame(&mut rt);
        assert!(rt.find("replying-banner").is_some());
        assert_eq!(
            rt.state
                .inbox()
                .unwrap()
                .replying_to
                .as_ref()
                .map(|(_, r)| r.message_id),
            Some(11)
        );
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn photo_thumbnail_and_image_viewer_render_safely() {
        let dir =
            std::env::temp_dir().join(format!("telerush-img-test-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&dir).unwrap();
        let bmp_path = dir.join("tiny.bmp");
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
        bmp[54..57].copy_from_slice(&[0, 128, 0]);
        bmp[57..60].copy_from_slice(&[0, 128, 255]);
        std::fs::write(&bmp_path, &bmp).unwrap();
        let bmp_path = std::fs::canonicalize(&bmp_path).unwrap();

        let (mut rt, _rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        let path_clone = bmp_path.clone();
        let path_for_thumb = bmp_path.clone();
        rt.update(move |s, _| {
            if let Step::Ready(i) = &mut s.step {
                if let Some((w, h, rgba)) = load_image_preview(&path_for_thumb, 320) {
                    i.thumbnails.insert(
                        path_for_thumb.clone(),
                        (w, h, Pixels::from_rgba(w, h, rgba)),
                    );
                }
                i.snapshot.messages[0].attachment = Some(Attachment {
                    label: "Photo".into(),
                    file_name: Some("tiny.bmp".into()),
                    mime_type: Some("image/bmp".into()),
                    dimensions: Some((2, 1)),
                    file_id: 99,
                    size: bmp.len() as u64,
                    status: Transfer::Saved,
                    saved_path: Some(path_clone.clone()),
                    local_path: Some(path_clone),
                });
            }
        });
        frame(&mut rt);
        assert!(rt.find("photo-thumb").is_some());
        rt.click("photo-thumb");
        frame(&mut rt);
        assert!(rt.find("viewer-image").is_some());
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinned_message_banner_renders_in_conversation() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.pinned_message = Some(telerush_rune::messaging::PinnedMessage {
                    message_id: 99,
                    sender: "Sam".into(),
                    snippet: "Meeting at 3pm".into(),
                });
            }
        });
        frame(&mut rt);
        assert!(rt.find("pinned-banner").is_some());
        rt.click("pinned-banner");
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::JumpToMessage {
                chat: 1,
                message_id: 99
            }))
        ));
        assert_eq!(rt.state.inbox().unwrap().highlighted_message, Some(99));
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn forward_message_picker_dispatches_and_closes() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.chats.push(Chat {
                    id: 2,
                    title: "Target Chat".into(),
                    can_send: true,
                    ..Default::default()
                });
            }
        });
        rt.click("chat-1");
        event(&mut rt, Some(1));
        frame(&mut rt);
        let (x, y) = rt.find("bubble-1-11").expect("missing bubble-1-11");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("forward")).unwrap();
        frame(&mut rt);
        assert!(rt.find("forward-picker").is_some());
        rt.click("forward-to-2");
        frame(&mut rt);
        assert!(rt.find("forward-picker").is_none());
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Forward {
                from_chat: 1,
                message_id: 11,
                to_chat: 2
            }))
        ));
    }

    #[test]
    fn message_reactions_render_and_toggle_from_context_menu() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.messages[0]
                    .reactions
                    .push(telerush_rune::messaging::Reaction {
                        emoji: "👍".into(),
                        count: 2,
                        chosen: false,
                    });
            }
        });
        frame(&mut rt);
        assert!(rt.find("reactions-row").is_some());
        let (x, y) = rt.find("bubble-1-11").expect("missing bubble-1-11");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("react:👍")).unwrap();
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::ToggleReaction {
                chat: 1,
                message_id: 11,
                ref emoji,
                add: true
            })) if emoji == "👍"
        ));
    }

    #[test]
    fn global_message_search_toggles_and_opens_hit_chat() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("global-search-toggle");
        frame(&mut rt);
        assert!(rt.find("global-search-results").is_some());
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.search.text = "needle".into();
                i.snapshot.global_search_results = vec![telerush_rune::messaging::SearchHit {
                    chat_id: 1,
                    chat_title: "Sample".into(),
                    message_id: 42,
                    sender: "Sam".into(),
                    snippet: "Found needle".into(),
                    date: 0,
                }];
            }
        });
        frame(&mut rt);
        rt.click("gsearch-1-42");
        frame(&mut rt);
        assert!(rt.find("global-search-results").is_none());
        assert_eq!(rt.state.inbox().unwrap().selected, Some(1));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::JumpToMessage {
                chat: 1,
                message_id: 42
            }))
        ));
        assert_eq!(rt.state.inbox().unwrap().highlighted_message, Some(42));
    }

    #[test]
    fn rich_media_cards_render_in_bubbles() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.messages[0].rich_media = Some(RichMedia::Poll {
                    question: "Best toolkit?".into(),
                    options: vec![("Rune".into(), 5, 100)],
                    chosen_options: Vec::new(),
                    allows_multiple: false,
                    total_voters: 5,
                    is_closed: false,
                });
            }
        });
        frame(&mut rt);
        assert!(rt.find("rich-media").is_some());
        rt.click("poll-opt-1-11-0");
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::VotePoll {
                chat: 1,
                message_id: 11,
                ref option_ids
            })) if option_ids == &[0]
        ));
        let (x, y) = rt.find("bubble-1-11").expect("bubble-1-11");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("pin-msg")).unwrap();
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::PinMessage {
                chat: 1,
                message_id: 11,
                pin: true
            }))
        ));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.messages[0].text = "bold link".into();
                i.snapshot.messages[0].entities = vec![
                    TextEntity {
                        offset: 0,
                        length: 4,
                        kind: EntityKind::Bold,
                    },
                    TextEntity {
                        offset: 5,
                        length: 4,
                        kind: EntityKind::TextUrl("https://example.com".into()),
                    },
                ];
            }
        });
        frame(&mut rt);
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn connection_banner_and_private_online_status_render() {
        let (mut rt, _rx) = ready(false, (1000.0, 700.0));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.connection = ConnectionState::WaitingForNetwork;
                i.snapshot.chats[0].online = true;
                i.snapshot.chats[0].status = "Online".into();
            }
        });
        frame(&mut rt);
        assert!(rt.find("connection-banner").is_some());
        assert!(rt.find("online-dot").is_some());
        rt.click("chat-1");
        event(&mut rt, Some(1));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.chats[0].online = true;
                i.snapshot.chats[0].status = "Online".into();
            }
        });
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Online"))
        );
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn new_chat_panel_and_join_leave_actions() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.click("new-chat-btn");
        frame(&mut rt);
        assert!(rt.find("new-chat-panel").is_some());
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.contact_results = vec![ContactHit {
                    chat_id: 0,
                    user_id: 77,
                    title: "Alice".into(),
                    username: "alice".into(),
                    is_channel: false,
                }];
            }
        });
        frame(&mut rt);
        rt.click("contact-hit-0-77");
        frame(&mut rt);
        assert!(rt.find("new-chat-panel").is_none());
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::ClearContactSearch))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::OpenUser(77)))
        ));

        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.chats[0].kind = ChatKind::Group;
                i.snapshot.chats[0].not_joined = true;
            }
        });
        rt.click("chat-1");
        event(&mut rt, Some(1));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.chats[0].kind = ChatKind::Group;
                i.snapshot.chats[0].not_joined = true;
            }
        });
        frame(&mut rt);
        rt.click("join-chat-btn");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::JoinChat(1)))
        ));

        rt.click("Info");
        frame(&mut rt);
        rt.click("leave-chat-btn");
        frame(&mut rt);
        rt.click("confirm-leave-btn");
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Close))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::LeaveChat(1)))
        ));
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn archived_folder_archive_action_saved_messages_and_server_draft() {
        let (mut rt, rx) = ready(false, (1000.0, 700.0));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.chats.push(Chat {
                    id: 99,
                    title: "Archived Chat".into(),
                    archived: true,
                    can_send: true,
                    ..Default::default()
                });
                i.snapshot.chats[0].server_draft = Some("Resume draft".into());
            }
        });
        frame(&mut rt);
        // Archived chat is hidden from All.
        assert!(rt.find("chat-99").is_none());
        // Switch to Archived folder triggers LoadArchive and shows chat-99.
        rt.click("Filter archived");
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::LoadArchive))
        ));
        assert!(rt.find("chat-99").is_some());
        // Back to All, selecting chat-1 prefills server_draft.
        rt.click("Filter all");
        frame(&mut rt);
        rt.click("chat-1");
        event(&mut rt, Some(1));
        assert_eq!(rt.state.inbox().unwrap().draft.text, "Resume draft");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        // Context menu Archive emits SetArchived.
        let (x, y) = rt.find("chat-1").expect("chat-1");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("archive")).unwrap();
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::SetArchived {
                chat: 1,
                archived: true
            }))
        ));
        // Saved Messages shortcut in Account menu.
        rt.click("Account");
        frame(&mut rt);
        rt.click("saved-messages-btn");
        frame(&mut rt);
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::OpenSavedMessages))
        ));
    }
}

impl Inbox {
    fn active(&self, id: i64) -> Option<&Chat> {
        if self.selected != Some(id) || self.snapshot.active != Some(id) {
            return None;
        }
        self.snapshot.chats.iter().find(|c| c.id == id)
    }

    fn draft_text(&self, id: i64) -> Option<&str> {
        if self.selected == Some(id) {
            let text = self.draft.text.trim();
            if !text.is_empty() {
                return Some(text);
            }
        }
        if let Some(text) = self.drafts.get(&id).map(|d| d.text.trim())
            && !text.is_empty()
        {
            return Some(text);
        }
        self.topic_drafts
            .iter()
            .find(|((cid, _), d)| *cid == id && !d.text.trim().is_empty())
            .map(|(_, d)| d.text.trim())
            .or_else(|| {
                self.snapshot
                    .chats
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| c.server_draft.as_deref())
                    .filter(|s| !s.trim().is_empty())
            })
    }

    fn has_draft(&self, id: i64) -> bool {
        self.draft_text(id).is_some()
    }

    fn is_pinned(&self, c: &Chat) -> bool {
        c.pinned || self.pinned.contains(&c.id)
    }

    fn filtered_chat_indices(&self) -> Vec<usize> {
        let query = self.search.text.trim().to_lowercase();
        let mut indices: Vec<usize> = self
            .snapshot
            .chats
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let folder_ok = match self.folder {
                    Folder::All => !c.archived,
                    Folder::Unread => !c.archived && (c.unread > 0 || c.marked_unread),
                    Folder::Pinned => !c.archived && self.is_pinned(c),
                    Folder::Drafts => !c.archived && self.has_draft(c.id),
                    Folder::Muted => !c.archived && c.muted,
                    Folder::Archived => c.archived,
                };
                folder_ok
                    && (query.is_empty()
                        || plain_name(&c.title).to_lowercase().contains(&query)
                        || plain_name(&c.preview).to_lowercase().contains(&query))
            })
            .map(|(idx, _)| idx)
            .collect();
        indices.sort_by(|&a, &b| {
            let ca = &self.snapshot.chats[a];
            let cb = &self.snapshot.chats[b];
            let pa = !self.is_pinned(ca);
            let pb = !self.is_pinned(cb);
            pa.cmp(&pb).then_with(|| match self.sort {
                SortOrder::Recent => a.cmp(&b),
                SortOrder::UnreadFirst => cb.unread.cmp(&ca.unread).then_with(|| a.cmp(&b)),
                SortOrder::NameAsc => plain_name(&ca.title)
                    .to_lowercase()
                    .cmp(&plain_name(&cb.title).to_lowercase())
                    .then_with(|| a.cmp(&b)),
            })
        });
        indices
    }

    fn folder_counts(&self) -> (usize, usize, usize, usize) {
        let (mut unread, mut pinned, mut drafts, mut muted) = (0, 0, 0, 0);
        for c in &self.snapshot.chats {
            if c.archived {
                continue;
            }
            if c.unread > 0 || c.marked_unread {
                unread += 1;
            }
            if self.is_pinned(c) {
                pinned += 1;
            }
            if self.has_draft(c.id) {
                drafts += 1;
            }
            if c.muted {
                muted += 1;
            }
        }
        (unread, pinned, drafts, muted)
    }

    fn find_matches(&self, chat: i64) -> Vec<i64> {
        if self.active(chat).is_none() {
            return Vec::new();
        }
        let query = self.find.text.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        self.snapshot
            .messages
            .iter()
            .filter(|m| {
                m.text.to_lowercase().contains(&query)
                    || m.attachment
                        .as_ref()
                        .is_some_and(|a| plain_name(&a.label).to_lowercase().contains(&query))
            })
            .map(|m| m.id)
            .collect()
    }

    pub(super) fn update(&mut self, next: Snapshot, tx: &mut Tx) {
        let first = self.snapshot.chats.is_empty();
        let jump_target = next.jump_target;
        let active_chat = next.active;
        self.snapshot = next;
        if let Some(mid) = jump_target {
            if self.highlighted_message != Some(mid) {
                self.highlighted_message = Some(mid);
            }
            if let Some(chat_id) = active_chat
                && self.snapshot.messages.iter().any(|m| m.id == mid)
            {
                tx.scroll_into_view(message_key(chat_id, mid));
            }
        }
        if self.focus_message
            && let Some(id) = self.selected
            && let Some(c) = self.active(id)
        {
            tx.focus(
                if c.can_send {
                    field_key(id)
                } else {
                    timeline_key(id)
                },
                true,
            );
            self.focus_message = false;
        } else if first
            && self.selected.is_none()
            && let Some(c) = self.snapshot.chats.first()
        {
            tx.focus(chat_key(c.id), true);
        }
    }
}

#[derive(Clone, Copy)]
struct Style {
    paper: u32,
    ink: u32,
    muted: u32,
    teal: u32,
    side: u32,
    selected: u32,
    divider: u32,
    scale: f32,
}

impl Style {
    fn selection_fill(self) -> Color {
        Color::srgb(self.teal).alpha(0.28)
    }

    fn hline(self) -> El {
        el().w_full().h(1.0).fill(Color::srgb(self.divider))
    }

    fn vline(self) -> El {
        el().w(1.0).h_full().fill(Color::srgb(self.divider))
    }

    fn copy(self, value: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
        let lh = match size as i32 {
            11 => 15.0,
            12 => 16.0,
            15 => 21.0,
            14 => 19.0,
            13 => 18.0,
            16 => 22.0,
            18 => 24.0,
            _ => (size * 1.38).round(),
        };
        text(value.into())
            .font(TextStyle::new(size * self.scale, weight).lh(lh * self.scale))
            .color(Color::srgb(color))
    }

    fn hint(self, value: impl Into<String>) -> El {
        self.copy(value, 13.0, 400.0, self.muted).w_full().wrap()
    }

    fn button(
        self,
        name: &'static str,
        enabled: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        self.button_with_key(name, name, enabled, action)
    }

    fn button_with_key(
        self,
        key: &'static str,
        name: &'static str,
        enabled: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        let send = enabled && name.starts_with("Send");
        let fg = if send {
            self.paper
        } else if enabled {
            self.ink
        } else {
            self.muted
        };
        let fill = if send {
            Color::srgb(self.teal)
        } else if enabled {
            Color::TRANSPARENT
        } else {
            Color::srgb(self.side).alpha(0.5)
        };
        let control = row()
            .key(key)
            .role("button")
            .label(name)
            .min_h(44.0)
            .min_w(44.0)
            .px(10.0)
            .center()
            .radius(8.0)
            .fill(fill)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(self.copy(name, 14.0, 600.0, fg));
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control
                .border(1.0, Color::srgb(self.divider))
                .disabled(true)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn icon_button(
        self,
        key: impl Into<String>,
        label: &'static str,
        kind: IconKind,
        primary: bool,
        active: bool,
        enabled: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        let (bg, fg) = match (enabled, primary, active) {
            (false, _, _) => (Color::srgb(self.side).alpha(0.5), self.muted),
            (true, true, _) => (Color::srgb(self.teal), self.paper),
            (true, false, true) => (Color::srgb(self.selected), self.teal),
            (true, false, false) => (Color::TRANSPARENT, self.ink),
        };
        let icon_size = 18.0 * self.scale.min(1.3);
        let control = row()
            .key(key.into())
            .role("button")
            .label(label)
            .min_h(44.0)
            .min_w(44.0)
            .center()
            .radius(8.0)
            .fill(bg)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(kind, icon_size, Color::srgb(fg)));
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control
                .border(1.0, Color::srgb(self.divider))
                .disabled(true)
        }
    }

    fn icon_text_button(
        self,
        key: impl Into<String>,
        label: &'static str,
        text_label: &'static str,
        kind: IconKind,
        active: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        let fg = if active { self.teal } else { self.ink };
        let bg = if active {
            Color::srgb(self.selected)
        } else {
            Color::TRANSPARENT
        };
        let icon_size = 16.0 * self.scale.min(1.3);
        row()
            .key(key.into())
            .role("button")
            .label(label)
            .min_h(44.0)
            .min_w(44.0)
            .px(10.0)
            .gap(6.0)
            .center()
            .radius(8.0)
            .fill(bg)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(fg).alpha(0.08))
            .on_press(action)
            .child(icons::render(kind, icon_size, Color::srgb(fg)))
            .child(self.copy(text_label, 13.0, 600.0, fg))
    }

    fn chat(self, inbox: &Inbox, index: usize, filtered_pos: usize, density: Density) -> El {
        let c = &inbox.snapshot.chats[index];
        let id = c.id;
        let chosen = !inbox.settings_open && !inbox.diagnostics_open && inbox.last_chat == Some(id);
        let title = plain_name(&c.title);
        let is_pinned = inbox.pinned.contains(&id);
        let (badge_sz, badge_r, bar_h) = if matches!(density, Density::Compact) {
            (32.0, 9.0, 30.0)
        } else {
            (36.0, 10.0, 34.0)
        };
        let accent_bar = el().w(3.0).h(bar_h).radius(2.0).fill(if chosen {
            Color::srgb(self.teal)
        } else {
            Color::TRANSPARENT
        });
        let monogram = row()
            .key("monogram")
            .size(badge_sz, badge_sz)
            .center()
            .radius(badge_r)
            .fill(Color::srgb(if chosen { self.teal } else { self.paper }))
            .border(
                1.0,
                Color::srgb(if chosen { self.teal } else { self.divider }),
            )
            .child(self.copy(
                initials(&title),
                12.0,
                600.0,
                if chosen { self.paper } else { self.ink },
            ));
        let mut line1 = row().w_full().gap(6.0).center_y().child(
            self.copy(
                &title,
                14.0,
                600.0,
                if chosen { self.teal } else { self.ink },
            )
            .grow(1.0)
            .shrink()
            .truncate(),
        );
        if matches!(c.kind, ChatKind::Forum | ChatKind::Channel) {
            line1 = line1.child(
                self.copy(c.kind.label(), 11.0, 500.0, self.muted)
                    .key("chat-kind"),
            );
        } else if c.online {
            line1 = line1.child(
                self.copy("●", 10.0, 600.0, self.teal)
                    .key("online-dot")
                    .label("Online"),
            );
        }
        if c.last_date > 0 {
            let stamp = format_sidebar_date(c.last_date, now_unix());
            line1 = line1.child(self.copy(stamp, 12.0, 400.0, self.muted).key("last-date"));
        }
        let draft_snippet = inbox.draft_text(id).map(|d| {
            let snippet: String = d.chars().take(48).collect();
            format!("Draft: {snippet}")
        });
        let (preview_body, preview_color) = if let Some(draft) = draft_snippet {
            (draft, self.teal)
        } else if c.typing {
            ("Typing…".to_owned(), self.teal)
        } else if c.last_outgoing && !c.preview.is_empty() {
            (
                format!(
                    "{} {}",
                    if c.last_read { "✓✓" } else { "✓" },
                    plain_name(&c.preview)
                ),
                self.muted,
            )
        } else {
            (plain_name(&c.preview), self.muted)
        };
        let mut line2 = row().w_full().gap(5.0).center_y().child(
            self.copy(preview_body, 13.0, 400.0, preview_color)
                .grow(1.0)
                .shrink()
                .truncate(),
        );
        if is_pinned {
            line2 = line2.child(row().key("pinned").child(icons::render(
                IconKind::Pin,
                13.0,
                Color::srgb(self.teal),
            )));
        }
        if c.muted {
            line2 = line2.child(row().key("muted").child(icons::render(
                IconKind::Mute,
                13.0,
                Color::srgb(self.muted),
            )));
        }
        if c.unread > 0 {
            line2 = line2.child(
                row()
                    .key("unread")
                    .px(6.0)
                    .min_h(18.0)
                    .center()
                    .radius(9.0)
                    .fill(Color::srgb(self.teal))
                    .child(self.copy(c.unread.to_string(), 11.0, 600.0, self.paper)),
            );
        }
        if chosen {
            line2 = line2.child(self.copy("✓", 12.0, 600.0, self.teal).key("selected"));
        }
        row()
            .w_full()
            .h(density.row_height(self.scale))
            .pl(4.0)
            .pr(12.0)
            .py(if matches!(density, Density::Compact) {
                5.0
            } else {
                8.0
            })
            .gap(8.0)
            .center_y()
            .role("button")
            .label(chat_accessible_label(c))
            .a11y_selected(chosen)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.05))
            .on_key(move |s: &mut Login, key, tx| {
                let Some(i) = s.inbox() else { return false };
                let filtered = i.filtered_chat_indices();
                let next = match key.key {
                    Key::Down => filtered_pos + 1,
                    Key::Up if filtered_pos == 0 => {
                        tx.focus("search-chats", true);
                        return true;
                    }
                    Key::Up => filtered_pos - 1,
                    _ => return false,
                };
                if let Some(&next_idx) = filtered.get(next)
                    && let Some(c) = i.snapshot.chats.get(next_idx)
                {
                    tx.scroll_into_view(chat_key(c.id));
                    tx.focus_when_shown(chat_key(c.id), true);
                }
                true
            })
            .on_press(move |s: &mut Login, tx: &mut Tx| s.select(Some(id), tx))
            .on_secondary_press(move |s: &mut Login, p, tx: &mut Tx| {
                s.open_chat_context_menu(id, p, tx);
            })
            .child(accent_bar)
            .child(monogram)
            .child(col().grow(1.0).shrink().gap(2.0).child(line1).child(line2))
    }

    fn folder_rail(self, inbox: &Inbox, narrow: bool) -> El {
        let (unread_count, pinned_count, drafts_count, muted_count) = inbox.folder_counts();
        let rail_w = if narrow { 52.0 } else { 56.0 };
        let rail_btn = |key: &'static str,
                        label: &'static str,
                        kind: IconKind,
                        count: usize,
                        selected: bool,
                        action: fn(&mut Login, &mut Tx)| {
            let fg = if selected { self.teal } else { self.muted };
            let bar = el().w(3.0).h(24.0).radius(2.0).fill(if selected {
                Color::srgb(self.teal)
            } else {
                Color::TRANSPARENT
            });
            let mut inner =
                col()
                    .center()
                    .gap(1.0)
                    .child(icons::render(kind, 18.0, Color::srgb(fg)));
            if count > 0 {
                inner = inner.child(self.copy(
                    if count > 99 {
                        "99+".to_owned()
                    } else {
                        count.to_string()
                    },
                    11.0,
                    600.0,
                    if selected { self.teal } else { self.ink },
                ));
            }
            let accessible = if count > 0 {
                format!("{label} ({count})")
            } else {
                label.to_owned()
            };
            row()
                .w_full()
                .min_h(44.0)
                .center_y()
                .gap(2.0)
                .child(bar)
                .child(
                    row()
                        .key(key)
                        .role("button")
                        .label(accessible)
                        .a11y_selected(selected)
                        .grow(1.0)
                        .min_h(44.0)
                        .center()
                        .radius(8.0)
                        .fill(if selected {
                            Color::srgb(self.selected)
                        } else {
                            Color::TRANSPARENT
                        })
                        .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                        .focusable(true)
                        .tab_always(true)
                        .press_on_return()
                        .hover(Color::srgb(self.ink).alpha(0.06))
                        .on_press(action)
                        .child(inner),
                )
        };
        col()
            .key("folder-rail")
            .w(rail_w)
            .h_full()
            .py(6.0)
            .pr(4.0)
            .gap(4.0)
            .fill(Color::srgb(self.side))
            .child(rail_btn(
                "Filter all",
                "All",
                IconKind::Chats,
                0,
                inbox.folder == Folder::All,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::All;
                    }
                },
            ))
            .child(rail_btn(
                "Filter unread",
                "Unread",
                IconKind::Unread,
                unread_count,
                inbox.folder == Folder::Unread,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Unread;
                    }
                },
            ))
            .child(rail_btn(
                "Filter pinned",
                "Pinned",
                IconKind::Pinned,
                pinned_count,
                inbox.folder == Folder::Pinned,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Pinned;
                    }
                },
            ))
            .child(rail_btn(
                "Filter drafts",
                "Drafts",
                IconKind::Edit,
                drafts_count,
                inbox.folder == Folder::Drafts,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Drafts;
                    }
                },
            ))
            .child(rail_btn(
                "Filter muted",
                "Muted",
                IconKind::Mute,
                muted_count,
                inbox.folder == Folder::Muted,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Muted;
                    }
                },
            ))
            .child(rail_btn(
                "Filter archived",
                "Archived",
                IconKind::Archive,
                inbox.snapshot.chats.iter().filter(|c| c.archived).count(),
                inbox.folder == Folder::Archived,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Archived;
                    }
                    s.request(Request::LoadArchive);
                },
            ))
            .child(col().grow(1.0).min_h(0.0))
            .child(
                self.icon_button(
                    "Diagnostics",
                    "Resources and Diagnostics",
                    IconKind::Activity,
                    false,
                    inbox.diagnostics_open,
                    true,
                    Login::toggle_diagnostics,
                )
                .w_full(),
            )
            .child(
                self.icon_button(
                    "Settings",
                    "Settings",
                    IconKind::Settings,
                    false,
                    inbox.settings_open,
                    true,
                    Login::shortcut_settings,
                )
                .w_full(),
            )
    }

    fn sidebar(self, inbox: &Inbox, narrow: bool, list_w: f32, settings: AppConfig) -> El {
        let snapshot = &inbox.snapshot;
        let query_active = !inbox.search.text.trim().is_empty();
        let filtered_indices = inbox.filtered_chat_indices();
        let filtered_ids: Vec<i64> = filtered_indices
            .iter()
            .map(|&idx| snapshot.chats[idx].id)
            .collect();
        let search_field = text_input(
            &inbox.search,
            TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
        )
        .key("search-chats")
        .label("Search chats")
        .placeholder("Search chats", Color::srgb(self.muted))
        .single_line()
        .color(Color::srgb(self.ink))
        .w_full()
        .on_edit_opt(|s: &mut Login| match &mut s.step {
            Step::Ready(i) => Some(&mut i.search),
            _ => None,
        })
        .on_escape(|s: &mut Login, tx| {
            if let Step::Ready(i) = &mut s.step
                && !i.search.text.is_empty()
            {
                i.search.text.clear();
                tx.focus("search-chats", true);
            }
        })
        .on_key_preview(|s: &mut Login, key, tx| {
            if matches!(key.key, Key::Down)
                && let Some(i) = s.inbox()
                && let Some(&first_idx) = i.filtered_chat_indices().first()
                && let Some(c) = i.snapshot.chats.get(first_idx)
            {
                tx.scroll_into_view(chat_key(c.id));
                tx.focus_when_shown(chat_key(c.id), true);
                return true;
            }
            false
        })
        .on_submit(|s: &mut Login, tx| {
            if let Some(i) = s.inbox()
                && !i.search.is_composing()
            {
                let query = i.search.text.trim().to_owned();
                if query.is_empty() {
                    return;
                }
                if i.global_search_open {
                    s.request(Request::GlobalSearch(query));
                } else if let Some(&first_idx) = i.filtered_chat_indices().first()
                    && let Some(c) = i.snapshot.chats.get(first_idx)
                {
                    let id = c.id;
                    s.select(Some(id), tx);
                }
            }
        });
        let mut search_box = row()
            .key("search-box")
            .w_full()
            .min_h(44.0)
            .pl(10.0)
            .pr(if inbox.search.text.is_empty() {
                10.0
            } else {
                2.0
            })
            .gap(6.0)
            .center_y()
            .radius(8.0)
            .fill(Color::srgb(self.paper))
            .border(1.0, Color::srgb(self.divider))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(
                IconKind::Search,
                15.0,
                Color::srgb(self.muted),
            ))
            .child(row().grow(1.0).shrink().center_y().child(search_field));
        if !inbox.search.text.is_empty() {
            search_box = search_box.child(self.icon_button(
                "Clear search",
                "Clear search",
                IconKind::Close,
                false,
                false,
                true,
                |s, tx| {
                    if let Step::Ready(i) = &mut s.step {
                        i.search.text.clear();
                        tx.focus("search-chats", true);
                    }
                },
            ));
        }
        let search_row = row()
            .key("search-wrap")
            .w_full()
            .px(12.0)
            .pb(6.0)
            .gap(6.0)
            .center_y()
            .child(row().grow(1.0).shrink().child(search_box))
            .child(self.button_with_key(
                "global-search-toggle",
                if inbox.global_search_open {
                    "Chats"
                } else {
                    "Messages"
                },
                true,
                |s, tx| {
                    let closing = if let Step::Ready(i) = &mut s.step {
                        i.global_search_open = !i.global_search_open;
                        tx.focus("search-chats", true);
                        !i.global_search_open
                    } else {
                        false
                    };
                    if closing {
                        s.request(Request::ClearGlobalSearch);
                    } else if let Some(q) = s
                        .inbox()
                        .map(|i| i.search.text.trim().to_owned())
                        .filter(|q| !q.is_empty())
                    {
                        s.request(Request::GlobalSearch(q));
                    }
                },
            ));
        let total = snapshot.chats.len();
        let shown = filtered_indices.len();
        let filtered_active = query_active || inbox.folder != Folder::All;
        let summary_text = if filtered_active {
            format!("{shown}/{total}")
        } else {
            total.to_string()
        };
        let header_row = row()
            .key("sidebar-header")
            .w_full()
            .h(48.0)
            .px(12.0)
            .gap(6.0)
            .justify_between()
            .center_y()
            .child(
                self.copy(inbox.folder.title(), 16.0, 650.0, self.ink)
                    .key("list-heading")
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(self.button_with_key("new-chat-btn", "New", true, |s, tx| {
                let closing = if let Step::Ready(i) = &mut s.step {
                    i.new_chat_open = !i.new_chat_open;
                    if i.new_chat_open {
                        tx.focus_when_shown("new-chat-input", true);
                        false
                    } else {
                        i.new_chat_query.text.clear();
                        true
                    }
                } else {
                    false
                };
                if closing {
                    s.request(Request::ClearContactSearch);
                }
            }))
            .child(self.icon_button(
                "Sort chats",
                inbox.sort.label(),
                IconKind::Sort,
                false,
                inbox.sort != SortOrder::Recent,
                true,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.sort = i.sort.next();
                    }
                },
            ));
        let mut tools_row = row()
            .key("sidebar-tools")
            .w_full()
            .px(12.0)
            .pb(6.0)
            .gap(6.0)
            .justify_between()
            .center_y()
            .child(
                self.copy(summary_text, 12.0, 400.0, self.muted)
                    .key("summary-count")
                    .grow(1.0)
                    .shrink()
                    .truncate()
                    .live_region(LiveRegion::Polite),
            );
        if filtered_active {
            tools_row = tools_row.child(self.icon_button(
                "Reset filters",
                "Reset filters",
                IconKind::Close,
                false,
                false,
                true,
                |s, tx| {
                    if let Step::Ready(i) = &mut s.step {
                        i.search.text.clear();
                        i.folder = Folder::All;
                        tx.focus("search-chats", true);
                    }
                },
            ));
        }
        let chats_ver = chats_version(inbox, &filtered_indices);
        let filtered_rc = Rc::new(filtered_indices);
        let row_indices_for_key = Rc::clone(&filtered_rc);
        let row_indices_for_view = Rc::clone(&filtered_rc);
        let list = col()
            .key("chat-rows")
            .w_full()
            .virtual_rows(
                filtered_rc.len(),
                settings.density.row_height(self.scale),
                move |s: &Login, pos| {
                    let i = s.inbox().unwrap();
                    let idx = row_indices_for_key[pos];
                    chat_key(i.snapshot.chats[idx].id).into()
                },
                move |s, pos| {
                    let i = s.inbox().unwrap();
                    let idx = row_indices_for_view[pos];
                    self.chat(i, idx, pos, settings.density)
                },
            )
            .virtual_rows_version((
                self.paper,
                self.scale.to_bits(),
                inbox.folder as u8,
                inbox.sort as u8,
                inbox.settings_open,
                inbox.diagnostics_open,
                settings.density as u8,
                filtered_ids,
                chats_ver,
            ));
        let mut list_col = col()
            .key("chat-list-col")
            .h_full()
            .fill(Color::srgb(self.side))
            .child(header_row);
        if snapshot.connection != ConnectionState::Ready {
            list_col = list_col.child(
                row()
                    .key("connection-banner")
                    .w_full()
                    .px(12.0)
                    .py(6.0)
                    .fill(Color::srgb(self.selected))
                    .child(
                        self.copy(snapshot.connection.label(), 12.0, 600.0, self.teal)
                            .live_region(LiveRegion::Polite),
                    ),
            );
        }
        if inbox.new_chat_open {
            let mut panel = col()
                .key("new-chat-panel")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(6.0)
                .fill(Color::srgb(self.paper))
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text_input(
                                &inbox.new_chat_query,
                                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
                            )
                            .key("new-chat-input")
                            .label("Search contacts or @username")
                            .placeholder("Name or @username", Color::srgb(self.muted))
                            .single_line()
                            .grow(1.0)
                            .shrink()
                            .color(Color::srgb(self.ink))
                            .on_edit_opt(|s: &mut Login| match &mut s.step {
                                Step::Ready(i) => Some(&mut i.new_chat_query),
                                _ => None,
                            })
                            .on_submit(|s: &mut Login, _| {
                                if let Some(q) =
                                    s.inbox().map(|i| i.new_chat_query.text.trim().to_owned())
                                    && !q.is_empty()
                                {
                                    s.request(Request::SearchContacts(q));
                                }
                            }),
                        )
                        .child(
                            self.button_with_key("new-chat-cancel", "Close", true, |s, _| {
                                if let Step::Ready(i) = &mut s.step {
                                    i.new_chat_open = false;
                                    i.new_chat_query.text.clear();
                                }
                                s.request(Request::ClearContactSearch);
                            }),
                        ),
                );
            if snapshot.searching_contacts {
                panel = panel.child(self.hint("Searching contacts…").key("contact-status"));
            } else if snapshot.contact_results.is_empty() {
                panel = panel.child(
                    self.hint("Type a contact name or @username and press Enter.")
                        .key("contact-status"),
                );
            } else {
                for hit in &snapshot.contact_results {
                    let chat_id = hit.chat_id;
                    let user_id = hit.user_id;
                    let label = if hit.username.is_empty() {
                        plain_name(&hit.title)
                    } else {
                        format!(
                            "{} (@{})",
                            plain_name(&hit.title),
                            plain_name(&hit.username)
                        )
                    };
                    panel = panel.child(
                        row()
                            .key(format!("contact-hit-{chat_id}-{user_id}"))
                            .role("button")
                            .label(label.clone())
                            .w_full()
                            .min_h(36.0)
                            .px(10.0)
                            .center_y()
                            .radius(6.0)
                            .fill(Color::srgb(self.side))
                            .focusable(true)
                            .press_on_return()
                            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                            .on_press(move |s: &mut Login, tx: &mut Tx| {
                                if let Step::Ready(i) = &mut s.step {
                                    i.new_chat_open = false;
                                    i.new_chat_query.text.clear();
                                }
                                s.request(Request::ClearContactSearch);
                                if chat_id != 0 {
                                    s.select(Some(chat_id), tx);
                                } else {
                                    s.request(Request::OpenUser(user_id));
                                }
                            })
                            .child(self.copy(label, 13.0, 500.0, self.ink).truncate()),
                    );
                }
            }
            list_col = list_col.child(panel).child(self.hline());
        }
        if !inbox.account_open {
            list_col = list_col.child(search_row);
            if inbox.global_search_open {
                let mut results = col()
                    .key("global-search-results")
                    .grow(1.0)
                    .min_h(96.0)
                    .w_full()
                    .px(12.0)
                    .py(6.0)
                    .gap(4.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    });
                if snapshot.searching_global {
                    results = results.child(self.hint("Searching messages…").key("gsearch-status"));
                } else if snapshot.global_search_results.is_empty() {
                    results = results.child(
                        self.hint("Press Enter to search messages across all chats.")
                            .key("gsearch-status"),
                    );
                } else {
                    for hit in &snapshot.global_search_results {
                        let chat_id = hit.chat_id;
                        let message_id = hit.message_id;
                        results = results.child(
                            col()
                                .key(format!("gsearch-{}-{}", hit.chat_id, hit.message_id))
                                .role("button")
                                .label(format!(
                                    "{}: {}",
                                    plain_name(&hit.chat_title),
                                    plain_name(&hit.snippet)
                                ))
                                .w_full()
                                .px(10.0)
                                .py(8.0)
                                .gap(2.0)
                                .radius(8.0)
                                .fill(Color::srgb(self.paper))
                                .border(1.0, Color::srgb(self.divider))
                                .focusable(true)
                                .press_on_return()
                                .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                                .on_press(move |s: &mut Login, tx: &mut Tx| {
                                    if let Step::Ready(i) = &mut s.step {
                                        i.global_search_open = false;
                                    }
                                    s.jump_to_message(chat_id, message_id, tx);
                                })
                                .child(
                                    self.copy(plain_name(&hit.chat_title), 13.0, 600.0, self.teal)
                                        .truncate(),
                                )
                                .child(
                                    self.copy(
                                        format!(
                                            "{}: {}",
                                            plain_name(&hit.sender),
                                            plain_name(&hit.snippet)
                                        ),
                                        13.0,
                                        400.0,
                                        self.ink,
                                    )
                                    .truncate(),
                                ),
                        );
                    }
                }
                list_col = list_col.child(self.hline()).child(results);
            } else {
                list_col = list_col.child(tools_row).child(self.hline()).child(
                    col()
                        .key("chat-list")
                        .grow(1.0)
                        .min_h(96.0)
                        .w_full()
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(list),
                );
            }
            if filtered_rc.is_empty() && query_active {
                list_col = list_col.child(
                    self.hint("No matching chats.")
                        .key("chat-status")
                        .padding(12.0)
                        .live_region(LiveRegion::Polite),
                );
            } else if filtered_rc.is_empty() && inbox.folder != Folder::All {
                let empty_msg = match inbox.folder {
                    Folder::Unread => "No unread chats.",
                    Folder::Pinned => "No pinned chats.",
                    Folder::Drafts => "No drafts.",
                    Folder::Muted => "No muted chats.",
                    Folder::Archived => "No archived chats.",
                    Folder::All => "No chats to show.",
                };
                list_col = list_col.child(
                    self.hint(empty_msg)
                        .key("chat-status")
                        .padding(12.0)
                        .live_region(LiveRegion::Polite),
                );
            } else if snapshot.loading_chats || snapshot.chats.is_empty() {
                list_col = list_col.child(
                    self.hint(if snapshot.loading_chats {
                        "Loading chats…"
                    } else {
                        "No chats to show."
                    })
                    .key("chat-status")
                    .padding(12.0),
                );
            }
        } else {
            list_col = list_col.child(col().grow(1.0).min_h(0.0));
        }
        if snapshot.more_chats || snapshot.chats.is_empty() {
            list_col = list_col.child(
                self.button("Load more chats", !snapshot.loading_chats, |s, _| {
                    s.request(Request::MoreChats)
                })
                .w_full(),
            );
        }
        let on = snapshot.notifications;
        let account_toggle = row()
            .key("Account")
            .role("button")
            .label("Account")
            .w_full()
            .min_h(44.0)
            .px(12.0)
            .center_y()
            .radius(8.0)
            .fill(Color::TRANSPARENT)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.08))
            .expanded(inbox.account_open)
            .on_press(|s: &mut Login, tx: &mut Tx| {
                if let Step::Ready(i) = &mut s.step {
                    i.account_open = !i.account_open;
                    tx.focus("Account", true);
                }
            })
            .child(self.copy("Account", 14.0, 600.0, self.ink).grow(1.0))
            .child(self.copy(
                if inbox.account_open { "−" } else { "+" },
                14.0,
                600.0,
                self.muted,
            ));
        let mut account = col()
            .key("account")
            .w_full()
            .max_h(320.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(8.0)
            .child(account_toggle);
        if inbox.account_open {
            account = account
                .on_escape(Login::close_account)
                .child(
                    self.button_with_key("saved-messages-btn", "Saved Messages", true, |s, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.account_open = false;
                        }
                        s.request(Request::OpenSavedMessages);
                    })
                    .w_full(),
                )
                .child(
                    self.button(
                        if on {
                            "Notifications: on"
                        } else {
                            "Notifications: off"
                        },
                        true,
                        move |s, _| s.request(Request::Notifications(!on)),
                    )
                    .w_full(),
                )
                .child(
                    self.button_with_key(
                        "Appearance",
                        settings.appearance.label(),
                        true,
                        Login::cycle_appearance,
                    )
                    .w_full(),
                )
                .child(self.button("Log out", true, |s, _| s.logout()).w_full());
            if on {
                account = account.child(
                    self.hint("Allow Script Editor in System Settings > Notifications. Alerts hide message details.")
                        .key("notification-help")
                        .px(8.0),
                );
            }
        }
        let list_col = list_col.child(self.hline()).child(account);
        let list_col = if narrow {
            list_col.grow(1.0).shrink()
        } else {
            list_col.w(list_w)
        };
        let sidebar = row()
            .key("sidebar")
            .h_full()
            .child(self.folder_rail(inbox, narrow))
            .child(self.vline())
            .child(list_col);
        if narrow { sidebar.w_full() } else { sidebar }
    }

    fn diagnostics_view(self, inbox: &Inbox, settings: AppConfig, width: f32) -> El {
        let diag = &inbox.diagnostics;
        let sys = diag.sys();
        let latest = diag.latest();
        let cpu_values: Vec<f32> = diag.samples().iter().map(|s| s.cpu_pct).collect();
        let has_footprint = latest.and_then(|s| s.footprint_bytes).is_some();
        let mem_values: Vec<f32> = diag
            .samples()
            .iter()
            .filter_map(|s| {
                if has_footprint {
                    s.footprint_bytes.map(|b| b as f32 / (1024.0 * 1024.0))
                } else {
                    Some(s.rss_kib as f32 / 1024.0)
                }
            })
            .collect();
        let cpu_text = latest
            .map(|s| format!("{:.1}%", s.cpu_pct))
            .unwrap_or_else(|| "n/a".to_owned());
        let rss_bytes = latest.map(|s| s.rss_kib.saturating_mul(1024));
        let rss_text = rss_bytes
            .map(format_bytes_short)
            .unwrap_or_else(|| "n/a".to_owned());
        let peak_rss_text = if diag.peak_rss_kib() > 0 {
            format_bytes_short(diag.peak_rss_kib().saturating_mul(1024))
        } else {
            "n/a".to_owned()
        };
        let footprint_text = latest
            .and_then(|s| s.footprint_bytes)
            .map(format_bytes_short)
            .unwrap_or_else(|| "Unavailable".to_owned());
        let peak_footprint_text = diag
            .peak_footprint_bytes()
            .map(format_bytes_short)
            .unwrap_or_else(|| "Unavailable".to_owned());
        let total_ram_text = sys
            .total_ram_bytes
            .map(format_bytes_short)
            .unwrap_or_else(|| "n/a".to_owned());
        let mem_card_title = if has_footprint {
            "Memory (footprint)"
        } else {
            "Memory (RSS)"
        };
        let mem_card_value = if has_footprint {
            format!("{footprint_text} / {total_ram_text}")
        } else {
            format!("{rss_text} / {total_ram_text}")
        };
        let mem_card_subtitle = if has_footprint {
            format!("Peak {peak_footprint_text} · RSS {rss_text}")
        } else {
            format!("Footprint unavailable · Peak RSS {peak_rss_text}")
        };
        let header = row()
            .key("diagnostics-header")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(2.0)
                    .child(
                        self.copy("Resources & Diagnostics", 18.0, 650.0, self.ink)
                            .key("diagnostics-title"),
                    )
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(self.copy(diag.uptime_text(), 12.0, 400.0, self.muted))
                            .child(
                                self.copy(
                                    if inbox.diagnostics_paused {
                                        "Paused"
                                    } else {
                                        "Live (2s)"
                                    },
                                    12.0,
                                    600.0,
                                    if inbox.diagnostics_paused {
                                        self.muted
                                    } else {
                                        self.teal
                                    },
                                )
                                .key("diag-live-badge"),
                            ),
                    ),
            )
            .child(
                self.button_with_key(
                    "Toggle diagnostics live",
                    if inbox.diagnostics_paused {
                        "Resume"
                    } else {
                        "Pause"
                    },
                    true,
                    |s, _| s.toggle_diagnostics_live(),
                )
                .label(if inbox.diagnostics_paused {
                    "Resume live updates"
                } else {
                    "Pause live updates"
                }),
            )
            .child(self.icon_button(
                "Refresh diagnostics",
                "Refresh diagnostics",
                IconKind::Retry,
                false,
                false,
                true,
                |s, _| s.refresh_diagnostics(),
            ))
            .child(self.icon_button(
                "Close diagnostics",
                "Close diagnostics",
                IconKind::Close,
                false,
                false,
                true,
                Login::close_diagnostics,
            ));
        let stroke = Color::srgb(self.teal);
        let fill = Color::srgb(self.teal).alpha(0.18);
        let cpu_card = col()
            .key("diag-cpu-card")
            .grow(1.0)
            .shrink()
            .padding(12.0)
            .gap(6.0)
            .radius(10.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(self.copy("CPU", 13.0, 600.0, self.muted))
            .child(
                self.copy(cpu_text.clone(), 20.0, 650.0, self.ink)
                    .key("diag-cpu-value"),
            )
            .child(self.copy(
                format!("{} cores · PID {}", sys.cores, diag.pid()),
                12.0,
                400.0,
                self.muted,
            ))
            .child(diagnostics::sparkline(
                &cpu_values,
                25.0,
                stroke,
                fill,
                48.0,
            ));
        let mem_card = col()
            .key("diag-mem-card")
            .grow(1.0)
            .shrink()
            .padding(12.0)
            .gap(6.0)
            .radius(10.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(self.copy(mem_card_title, 13.0, 600.0, self.muted))
            .child(
                self.copy(mem_card_value, 20.0, 650.0, self.ink)
                    .key("diag-mem-value"),
            )
            .child(self.copy(mem_card_subtitle, 12.0, 400.0, self.muted))
            .child(diagnostics::sparkline(
                &mem_values,
                64.0,
                stroke,
                fill,
                48.0,
            ));
        let cards = if width >= 560.0 {
            row().w_full().gap(12.0).child(cpu_card).child(mem_card)
        } else {
            col().w_full().gap(12.0).child(cpu_card).child(mem_card)
        };
        let mut body = col()
            .key("diagnostics-body")
            .w_full()
            .max_w(720.0)
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .child(cards);
        if let Some(status) = inbox.diagnostics_status {
            body = body.child(
                self.copy(status, 12.0, 400.0, self.muted)
                    .key("diag-status")
                    .live_region(LiveRegion::Polite),
            );
        }
        if let (Some(used), Some(total)) = (sys.disk_used_bytes, sys.disk_total_bytes) {
            let free = total.saturating_sub(used);
            let ratio = if total > 0 {
                used as f32 / total as f32
            } else {
                0.0
            };
            body = body.child(
                col()
                    .key("diag-disk-card")
                    .w_full()
                    .padding(12.0)
                    .gap(6.0)
                    .radius(10.0)
                    .fill(Color::srgb(self.side))
                    .border(1.0, Color::srgb(self.divider))
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .child(
                                self.copy(
                                    format!("Disk {} free", format_bytes_short(free)),
                                    13.0,
                                    600.0,
                                    self.ink,
                                )
                                .grow(1.0),
                            )
                            .child(self.copy(
                                format!(
                                    "{} / {}",
                                    format_bytes_short(used),
                                    format_bytes_short(total)
                                ),
                                12.0,
                                400.0,
                                self.muted,
                            )),
                    )
                    .child(diagnostics::usage_bar(
                        ratio,
                        Color::srgb(self.divider),
                        Color::srgb(self.teal),
                    )),
            );
        }
        let kv_row = |label: &'static str, value: String| {
            col()
                .w_full()
                .child(
                    row()
                        .w_full()
                        .px(12.0)
                        .py(8.0)
                        .center_y()
                        .child(self.copy(label, 13.0, 400.0, self.muted).grow(1.0))
                        .child(self.copy(value, 13.0, 600.0, self.ink)),
                )
                .child(self.hline())
        };
        let (unread, pinned, drafts, muted) = inbox.folder_counts();
        let table = col()
            .key("diag-table")
            .w_full()
            .radius(10.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(kv_row("Process", "TeleRush Rune (Live)".to_owned()))
            .child(kv_row("CPU", cpu_text))
            .child(kv_row("Physical footprint", footprint_text))
            .child(kv_row("Peak footprint", peak_footprint_text))
            .child(kv_row(
                "Resident (RSS)",
                format!("{rss_text} (peak {peak_rss_text})"),
            ))
            .child(kv_row("Physical memory", total_ram_text))
            .child(kv_row("Samples", diag.sample_count().to_string()))
            .child(kv_row(
                "Chats loaded",
                inbox.snapshot.chats.len().to_string(),
            ))
            .child(kv_row(
                "Messages in view",
                inbox.snapshot.messages.len().to_string(),
            ))
            .child(kv_row(
                "Unread / Pinned / Drafts / Muted",
                format!("{unread} / {pinned} / {drafts} / {muted}"),
            ))
            .child(
                row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .center_y()
                    .child(
                        self.copy("Active config", 13.0, 400.0, self.muted)
                            .grow(1.0),
                    )
                    .child(self.copy(
                        format!(
                            "{} · {} · {} · {}",
                            settings.appearance.name(),
                            settings.text_scale.name(),
                            settings.density.name(),
                            settings.sidebar_width.name()
                        ),
                        13.0,
                        600.0,
                        self.ink,
                    )),
            );
        body = body.child(table);
        col()
            .key("diagnostics-pane")
            .grow(1.0)
            .shrink()
            .h_full()
            .on_escape(Login::close_diagnostics)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
    }

    fn settings_view(self, inbox: &Inbox, settings: AppConfig) -> El {
        let on = inbox.snapshot.notifications;
        let option = |key: &'static str,
                      label: &'static str,
                      selected: bool,
                      action: fn(&mut Login, &mut Tx)| {
            let fg = if selected { self.teal } else { self.ink };
            let bg = if selected {
                Color::srgb(self.selected)
            } else {
                Color::TRANSPARENT
            };
            let mut item = row()
                .key(key)
                .role("button")
                .label(label)
                .a11y_selected(selected)
                .min_h(44.0)
                .min_w(44.0)
                .px(12.0)
                .gap(6.0)
                .center_y()
                .radius(8.0)
                .fill(bg)
                .border(
                    1.0,
                    Color::srgb(if selected { self.teal } else { self.divider }),
                )
                .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
                .child(self.copy(label, 14.0, 600.0, fg));
            if selected {
                item = item.child(self.copy("✓", 14.0, 600.0, self.teal));
            }
            item
        };
        let section = |title: &'static str, controls: El| {
            col()
                .w_full()
                .gap(4.0)
                .child(self.copy(title, 14.0, 600.0, self.ink))
                .child(controls)
        };
        let header = row()
            .key("settings-header")
            .w_full()
            .px(16.0)
            .py(6.0)
            .gap(8.0)
            .center_y()
            .child(
                self.copy("Settings", 18.0, 650.0, self.ink)
                    .key("settings-title")
                    .grow(1.0),
            )
            .child(self.icon_button(
                "Done",
                "Done",
                IconKind::Close,
                false,
                false,
                true,
                Login::close_settings,
            ));
        let mut body = col()
            .key("settings-body")
            .w_full()
            .max_w(600.0)
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .child(section(
                "Appearance",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-appearance-system",
                        "System",
                        settings.appearance == Appearance::System,
                        |s, _| s.update_config(|c| c.appearance = Appearance::System),
                    ))
                    .child(option(
                        "set-appearance-light",
                        "Light",
                        settings.appearance == Appearance::Light,
                        |s, _| s.update_config(|c| c.appearance = Appearance::Light),
                    ))
                    .child(option(
                        "set-appearance-dark",
                        "Dark",
                        settings.appearance == Appearance::Dark,
                        |s, _| s.update_config(|c| c.appearance = Appearance::Dark),
                    )),
            ))
            .child(section(
                "Text size",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-scale-small",
                        "Small",
                        settings.text_scale == TextScale::Small,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::Small),
                    ))
                    .child(option(
                        "set-scale-default",
                        "Default",
                        settings.text_scale == TextScale::Default,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::Default),
                    ))
                    .child(option(
                        "set-scale-large",
                        "Large",
                        settings.text_scale == TextScale::Large,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::Large),
                    ))
                    .child(option(
                        "set-scale-xl",
                        "Extra Large",
                        settings.text_scale == TextScale::ExtraLarge,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::ExtraLarge),
                    )),
            ))
            .child(section(
                "Message density",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-density-comfortable",
                        "Comfortable",
                        settings.density == Density::Comfortable,
                        |s, _| s.update_config(|c| c.density = Density::Comfortable),
                    ))
                    .child(option(
                        "set-density-compact",
                        "Compact",
                        settings.density == Density::Compact,
                        |s, _| s.update_config(|c| c.density = Density::Compact),
                    )),
            ))
            .child(section(
                "Send shortcut",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-send-return",
                        "Return sends",
                        settings.send_shortcut == SendShortcut::ReturnSends,
                        |s, _| s.update_config(|c| c.send_shortcut = SendShortcut::ReturnSends),
                    ))
                    .child(option(
                        "set-send-cmd-return",
                        "Cmd+Return sends",
                        settings.send_shortcut == SendShortcut::CmdReturnSends,
                        |s, _| s.update_config(|c| c.send_shortcut = SendShortcut::CmdReturnSends),
                    )),
            ))
            .child(section(
                "Sidebar width",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-sidebar-compact",
                        "Compact",
                        settings.sidebar_width == SidebarWidth::Compact,
                        |s, _| s.update_config(|c| c.sidebar_width = SidebarWidth::Compact),
                    ))
                    .child(option(
                        "set-sidebar-standard",
                        "Standard",
                        settings.sidebar_width == SidebarWidth::Standard,
                        |s, _| s.update_config(|c| c.sidebar_width = SidebarWidth::Standard),
                    ))
                    .child(option(
                        "set-sidebar-wide",
                        "Wide",
                        settings.sidebar_width == SidebarWidth::Wide,
                        |s, _| s.update_config(|c| c.sidebar_width = SidebarWidth::Wide),
                    )),
            ))
            .child(section(
                "Notifications",
                row().child(self.button_with_key(
                    "Settings notifications",
                    if on {
                        "Notifications: on"
                    } else {
                        "Notifications: off"
                    },
                    true,
                    move |s, _| s.request(Request::Notifications(!on)),
                )),
            ))
            .child(
                col().w_full().gap(8.0).child(self.hline()).child(
                    row()
                        .gap(8.0)
                        .flex_wrap()
                        .center_y()
                        .child(self.button_with_key(
                            "Reset settings",
                            "Reset to defaults",
                            true,
                            |s, _| {
                                s.reset_settings();
                                if let Step::Ready(i) = &mut s.step {
                                    i.settings_notice = Some("Settings reset to defaults.");
                                }
                            },
                        )),
                ),
            );
        if let Some(notice) = inbox.settings_notice {
            body = body.child(
                self.hint(notice)
                    .key("settings-notice")
                    .live_region(LiveRegion::Polite),
            );
        }
        col()
            .key("settings-pane")
            .grow(1.0)
            .shrink()
            .h_full()
            .on_escape(Login::close_settings)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn message(
        self,
        chat: i64,
        can_send: bool,
        messages: &[Message],
        n: usize,
        density: Density,
        active_match: Option<i64>,
        selected_message: Option<i64>,
        highlighted_message: Option<i64>,
        copied: bool,
        thumb: Option<&(u32, u32, Pixels)>,
    ) -> El {
        let m = &messages[n];
        let id = m.id;
        let is_selected = selected_message == Some(id);
        let is_highlighted = highlighted_message == Some(id);
        let same =
            n > 0 && messages[n - 1].sender == m.sender && messages[n - 1].outgoing == m.outgoing;
        let meta = message_meta_text(m);
        let bubble_label = {
            let sender_label = if m.outgoing {
                "You".to_owned()
            } else {
                plain_name(&m.sender)
            };
            if meta.is_empty() {
                format!("{sender_label}: {}", m.text)
            } else {
                format!("{sender_label}: {} ({meta})", m.text)
            }
        };
        let (bubble_px, bubble_py) = density.bubble_padding();
        let mut item = col()
            .key(format!("bubble-{chat}-{id}"))
            .max_w(560.0 * self.scale)
            .shrink()
            .px(bubble_px)
            .py(bubble_py)
            .gap(4.0)
            .radius(14.0)
            .fill(Color::srgb(if m.outgoing {
                self.selected
            } else {
                self.side
            }))
            .role("button")
            .label(bubble_label)
            .a11y_selected(is_selected)
            .focusable(true)
            .press_on_return()
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .on_press(move |s: &mut Login, _: &mut Tx| {
                if let Step::Ready(i) = &mut s.step {
                    i.highlighted_message = None;
                    i.selected_message = if i.selected_message == Some(id) {
                        None
                    } else {
                        Some(id)
                    };
                }
            })
            .on_secondary_press(move |s: &mut Login, p, tx: &mut Tx| {
                s.open_message_context_menu(chat, id, p, tx);
            });
        if is_selected {
            item = item.on_escape(|s: &mut Login, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.selected_message = None;
                }
            });
        }
        if active_match == Some(id) || is_highlighted {
            item = item.border(2.0, Color::srgb(self.teal));
        } else if is_selected {
            item = item.border(1.5, Color::srgb(self.teal));
        } else if !m.outgoing {
            item = item.border(1.0, Color::srgb(self.divider));
        }
        if !same {
            item = item.child(
                self.copy(
                    if m.outgoing {
                        "You".to_owned()
                    } else {
                        plain_name(&m.sender)
                    },
                    13.0,
                    600.0,
                    if m.outgoing { self.teal } else { self.muted },
                )
                .key("sender")
                .selectable(true)
                .selection_color(self.selection_fill())
                .wrap_anywhere()
                .shrink(),
            );
        }
        if let Some(reply) = &m.reply_to {
            let reply_id = reply.message_id;
            let quote_label = format!("{}: {}", reply.sender, reply.snippet);
            item = item.child(
                row()
                    .key("quoted-reply")
                    .role("button")
                    .label(format!("Jump to quoted message from {}", reply.sender))
                    .gap(8.0)
                    .center_y()
                    .focusable(true)
                    .press_on_return()
                    .on_press(move |s: &mut Login, tx: &mut Tx| {
                        s.jump_to_message(chat, reply_id, tx);
                    })
                    .child(
                        col()
                            .w(2.0)
                            .h(16.0 * self.scale)
                            .fill(Color::srgb(self.teal)),
                    )
                    .child(
                        self.copy(quote_label, 13.0, 400.0, self.muted)
                            .shrink()
                            .wrap_anywhere(),
                    ),
            );
        }
        if !m.text.is_empty() {
            let mut body_col = col().key("body").gap(4.0).shrink();
            if !m.entities.is_empty() {
                let text_str = m.text.to_string();
                let mut spans_vec = Vec::new();
                let mut links = Vec::new();
                for ent in &m.entities {
                    let start = ent.offset;
                    let end = ent.offset.saturating_add(ent.length);
                    if end > text_str.len()
                        || !text_str.is_char_boundary(start)
                        || !text_str.is_char_boundary(end)
                    {
                        continue;
                    }
                    match &ent.kind {
                        EntityKind::Bold => {
                            spans_vec.push(Span::new(start, end).bold());
                        }
                        EntityKind::Italic => {
                            spans_vec.push(Span::new(start, end).italic());
                        }
                        EntityKind::Code | EntityKind::Pre => {
                            spans_vec.push(
                                Span::new(start, end)
                                    .mono()
                                    .size(13.0 * self.scale)
                                    .bg(Color::srgb(self.paper), 3.0),
                            );
                        }
                        EntityKind::Spoiler => {
                            spans_vec.push(
                                Span::new(start, end)
                                    .color(Color::srgb(self.muted))
                                    .bg(Color::srgb(self.divider), 2.0),
                            );
                        }
                        EntityKind::Mention => {
                            spans_vec.push(Span::new(start, end).color(Color::srgb(self.teal)));
                        }
                        EntityKind::Url => {
                            let url = text_str[start..end].to_owned();
                            spans_vec.push(
                                Span::new(start, end)
                                    .color(Color::srgb(self.teal))
                                    .weight(500.0),
                            );
                            links.push((start..end, url));
                        }
                        EntityKind::TextUrl(url) => {
                            spans_vec.push(
                                Span::new(start, end)
                                    .color(Color::srgb(self.teal))
                                    .weight(500.0),
                            );
                            links.push((start..end, url.to_string()));
                        }
                    }
                }
                let mut p = rich(text_str, spans_vec)
                    .font(TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale))
                    .color(Color::srgb(self.ink))
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .shrink();
                let has_links = !links.is_empty();
                for (range, url) in links {
                    p = p.link(
                        Link::new(range, url.clone())
                            .href(url.clone())
                            .label(format!("Open link {url}"))
                            .hover(
                                LinkPaint::new()
                                    .underline(Color::srgb(self.teal))
                                    .bg(Color::srgb(self.teal).alpha(0.10)),
                            )
                            .focused(LinkPaint::new().ring(Color::srgb(self.teal), 2.0)),
                    );
                }
                if has_links {
                    p = p.on_link(|s: &mut Login, url, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.confirm_url = Some(url.to_owned());
                        }
                    });
                }
                body_col = body_col.child(p);
            } else {
                for block in parse_rich_blocks(&m.text) {
                    match block {
                        RichBlock::CodeBlock(code) => {
                            body_col = body_col.child(
                                col()
                                    .key("code-block")
                                    .shrink()
                                    .px(10.0)
                                    .py(8.0)
                                    .radius(8.0)
                                    .fill(Color::srgb(self.paper))
                                    .border(1.0, Color::srgb(self.divider))
                                    .child(
                                        text(code)
                                            .font(
                                                TextStyle::new(13.0 * self.scale, 400.0)
                                                    .family(rune::Family::Named("ui-monospace"))
                                                    .lh(18.0 * self.scale),
                                            )
                                            .color(Color::srgb(self.ink))
                                            .selectable(true)
                                            .selection_color(self.selection_fill())
                                            .wrap_anywhere()
                                            .shrink(),
                                    ),
                            );
                        }
                        RichBlock::Paragraph(spans) => {
                            let mut content = String::new();
                            let mut spans_vec = Vec::new();
                            let mut links = Vec::new();
                            for span in spans {
                                match span {
                                    InlineSpan::Plain(t) => content.push_str(&t),
                                    InlineSpan::Code(code) => {
                                        let start = content.len();
                                        content.push_str(&code);
                                        let end = content.len();
                                        spans_vec.push(
                                            Span::new(start, end)
                                                .mono()
                                                .size(13.0 * self.scale)
                                                .bg(Color::srgb(self.paper), 3.0),
                                        );
                                    }
                                    InlineSpan::Link(url) => {
                                        let start = content.len();
                                        content.push_str(&url);
                                        let end = content.len();
                                        spans_vec.push(
                                            Span::new(start, end)
                                                .color(Color::srgb(self.teal))
                                                .weight(500.0),
                                        );
                                        links.push((start..end, url));
                                    }
                                }
                            }
                            let mut p = if spans_vec.is_empty() {
                                text(content)
                            } else {
                                rich(content, spans_vec)
                            }
                            .font(TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale))
                            .color(Color::srgb(self.ink))
                            .selectable(true)
                            .selection_color(self.selection_fill())
                            .wrap_anywhere()
                            .shrink();
                            let has_links = !links.is_empty();
                            for (range, url) in links {
                                p = p.link(
                                    Link::new(range, url.clone())
                                        .href(url.clone())
                                        .label(format!("Open link {url}"))
                                        .hover(
                                            LinkPaint::new()
                                                .underline(Color::srgb(self.teal))
                                                .bg(Color::srgb(self.teal).alpha(0.10)),
                                        )
                                        .focused(
                                            LinkPaint::new().ring(Color::srgb(self.teal), 2.0),
                                        ),
                                );
                            }
                            if has_links {
                                p = p.on_link(|s: &mut Login, url, _| {
                                    if let Step::Ready(i) = &mut s.step {
                                        i.confirm_url = Some(url.to_owned());
                                    }
                                });
                            }
                            body_col = body_col.child(p);
                        }
                    }
                }
            }
            item = item.child(body_col);
        }
        if let Some(rm) = &m.rich_media {
            let mut card = col()
                .key("rich-media")
                .shrink()
                .px(10.0)
                .py(8.0)
                .gap(4.0)
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider));
            match rm {
                RichMedia::Poll {
                    question,
                    options,
                    chosen_options,
                    allows_multiple,
                    total_voters,
                    is_closed,
                } => {
                    card = card.child(
                        self.copy(plain_name(question), 14.0, 600.0, self.ink)
                            .wrap_anywhere()
                            .shrink(),
                    );
                    for (opt_idx, (opt, count, pct)) in options.iter().enumerate() {
                        let chosen = chosen_options.contains(&opt_idx);
                        let label = format!(
                            "{} {} — {}% ({})",
                            if chosen { "✓" } else { "○" },
                            plain_name(opt),
                            pct,
                            count
                        );
                        let mut opt_row = row()
                            .key(format!("poll-opt-{chat}-{id}-{opt_idx}"))
                            .w_full()
                            .px(8.0)
                            .py(5.0)
                            .radius(6.0)
                            .fill(if chosen {
                                Color::srgb(self.selected)
                            } else {
                                Color::TRANSPARENT
                            })
                            .child(
                                self.copy(
                                    label.clone(),
                                    13.0,
                                    if chosen { 600.0 } else { 400.0 },
                                    if chosen { self.teal } else { self.muted },
                                )
                                .wrap_anywhere()
                                .shrink(),
                            );
                        if !*is_closed {
                            let mut next_ids: Vec<i32> = if *allows_multiple {
                                chosen_options.iter().map(|&x| x as i32).collect()
                            } else {
                                Vec::new()
                            };
                            if chosen {
                                next_ids.retain(|&x| x != opt_idx as i32);
                            } else {
                                next_ids.push(opt_idx as i32);
                            }
                            opt_row = opt_row
                                .role("button")
                                .label(label)
                                .focusable(true)
                                .press_on_return()
                                .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                                .hover(Color::srgb(self.teal).alpha(0.08))
                                .on_press(move |s: &mut Login| {
                                    s.request(Request::VotePoll {
                                        chat,
                                        message_id: id,
                                        option_ids: next_ids.clone(),
                                    });
                                });
                        }
                        card = card.child(opt_row);
                    }
                    let footer = if *is_closed {
                        format!("Poll closed · {total_voters} votes")
                    } else {
                        format!("{total_voters} votes")
                    };
                    card = card.child(self.copy(footer, 12.0, 500.0, self.teal));
                }
                RichMedia::Voice { duration_secs } => {
                    card = card.child(self.copy(
                        format!(
                            "Voice message · {}:{:02}",
                            duration_secs / 60,
                            duration_secs % 60
                        ),
                        13.0,
                        500.0,
                        self.ink,
                    ));
                }
                RichMedia::Video {
                    duration_secs,
                    is_note,
                } => {
                    let kind = if *is_note { "Video note" } else { "Video" };
                    card = card.child(self.copy(
                        format!("{kind} · {}:{:02}", duration_secs / 60, duration_secs % 60),
                        13.0,
                        500.0,
                        self.ink,
                    ));
                }
                RichMedia::Sticker { emoji } => {
                    card = card
                        .child(self.copy(emoji.to_string(), 28.0, 400.0, self.ink))
                        .child(self.copy("Sticker", 12.0, 400.0, self.muted));
                }
            }
            item = item.child(card);
        }
        if let Some(file) = &m.attachment {
            if let Some((tw, th, pixels)) = thumb {
                let max_w = 260.0 * self.scale;
                let max_h = 220.0 * self.scale;
                let ratio = (max_w / (*tw).max(1) as f32)
                    .min(max_h / (*th).max(1) as f32)
                    .min(1.0);
                let disp_w = ((*tw as f32) * ratio).max(48.0);
                let disp_h = ((*th as f32) * ratio).max(36.0);
                item = item.child(
                    row()
                        .key("photo-thumb")
                        .role("button")
                        .label("Open image preview")
                        .radius(8.0)
                        .border(1.0, Color::srgb(self.divider))
                        .fill(Color::srgb(self.paper))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .on_press(move |s: &mut Login, tx: &mut Tx| s.open_viewer(chat, id, tx))
                        .child(
                            row()
                                .size(disp_w, disp_h)
                                .pixels_fit(pixels, SurfaceFit::Fit)
                                .label("Photo thumbnail"),
                        ),
                );
            }
            item = item.child(
                self.copy(attachment_summary(file), 13.0, 400.0, self.muted)
                    .key("file")
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .shrink(),
            );
            item = item.child(match file.status {
                Transfer::Available if file.size <= 20 * MIB => row().child(self.icon_button(
                    format!("download-{chat}-{id}"),
                    "Download to Downloads",
                    IconKind::Download,
                    false,
                    false,
                    true,
                    move |s, _| {
                        if s.inbox().and_then(|i| i.active(chat)).is_some() {
                            s.request(Request::Download { chat, message: id });
                        }
                    },
                )),
                Transfer::Downloading => self
                    .copy("Downloading…", 13.0, 400.0, self.muted)
                    .key("transfer"),
                Transfer::Saved => {
                    let mut saved_actions =
                        row()
                            .gap(6.0)
                            .flex_wrap()
                            .center_y()
                            .child(self.icon_button(
                                format!("view-{chat}-{id}"),
                                "View attachment",
                                IconKind::View,
                                false,
                                false,
                                true,
                                move |s, tx| s.open_viewer(chat, id, tx),
                            ));
                    if let Some(saved_path) = file.saved_path.clone()
                        && is_safe_download_path(&saved_path)
                    {
                        if matches!(file.label.as_ref(), "Voice" | "Video" | "Video note") {
                            let player_path = saved_path.clone();
                            saved_actions = saved_actions.child(
                                self.button("Open in player", true, move |_, _| {
                                    let _ = open_in_player(&player_path);
                                })
                                .key(format!("open-player-{chat}-{id}")),
                            );
                        }
                        saved_actions = saved_actions.child(
                            self.button("Reveal in Finder", true, move |_, _| {
                                let _ = reveal_in_finder(&saved_path);
                            })
                            .key(format!("reveal-{chat}-{id}")),
                        );
                    }
                    saved_actions
                }
                _ => self
                    .copy(
                        "Download unavailable. Limit: 20 MiB.",
                        13.0,
                        400.0,
                        self.muted,
                    )
                    .key("transfer")
                    .wrap_anywhere()
                    .shrink(),
            });
        }
        if m.failed {
            item = item.child(
                self.copy(
                    "Not sent. Check your connection and try again.",
                    13.0,
                    400.0,
                    self.muted,
                )
                .key("delivery")
                .wrap_anywhere()
                .shrink(),
            );
        }
        if !meta.is_empty() {
            item = item.child(
                row()
                    .key("meta-row")
                    .justify_end()
                    .child(self.copy(meta, 12.0, 400.0, self.muted).key("meta")),
            );
        }
        if !m.reactions.is_empty() {
            let mut r_row = row().key("reactions-row").gap(4.0).flex_wrap();
            for r in &m.reactions {
                let emoji = r.emoji.to_string();
                let next_add = !r.chosen;
                r_row = r_row.child(
                    row()
                        .key(format!("react-{chat}-{id}-{}", r.emoji))
                        .role("button")
                        .label(format!("Reaction {} {}", r.emoji, r.count))
                        .px(6.0)
                        .min_h(24.0)
                        .center()
                        .radius(12.0)
                        .fill(Color::srgb(if r.chosen {
                            self.selected
                        } else {
                            self.paper
                        }))
                        .border(
                            1.0,
                            Color::srgb(if r.chosen { self.teal } else { self.divider }),
                        )
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut Login| {
                            s.request(Request::ToggleReaction {
                                chat,
                                message_id: id,
                                emoji: emoji.clone(),
                                add: next_add,
                            });
                        })
                        .child(self.copy(
                            format!("{} {}", r.emoji, r.count),
                            12.0,
                            500.0,
                            if r.chosen { self.teal } else { self.ink },
                        )),
                );
            }
            item = item.child(r_row);
        }
        if m.failed && !m.text.is_empty() && can_send {
            let retry_text = m.text.to_string();
            item = item.child(row().key("retry-row").child(self.icon_button(
                format!("retry-{chat}-{id}"),
                "Retry sending message",
                IconKind::Retry,
                false,
                false,
                true,
                move |s, _| {
                    if s.inbox()
                        .and_then(|i| i.active(chat))
                        .is_some_and(|c| c.can_send)
                    {
                        s.request(Request::Send {
                            chat,
                            text: retry_text.clone(),
                        });
                    }
                },
            )));
        }
        let mut group = col()
            .gap(2.0)
            .max_w(560.0 * self.scale)
            .shrink()
            .child(item);
        if is_selected {
            let mut ctx_actions = row().key("message-actions").gap(6.0).flex_wrap().center_y();
            if can_send {
                let snippet: String = m.text.replace('\n', " ").chars().take(80).collect();
                let reply_info = ReplyInfo {
                    message_id: id,
                    sender: if m.outgoing {
                        "You".into()
                    } else {
                        plain_name(&m.sender).into()
                    },
                    snippet: if snippet.is_empty() {
                        "Attachment".into()
                    } else {
                        snippet.into()
                    },
                };
                ctx_actions = ctx_actions.child(self.icon_button(
                    format!("reply-{chat}-{id}"),
                    "Reply to message",
                    IconKind::Reply,
                    false,
                    false,
                    true,
                    move |s, tx| {
                        if let Step::Ready(i) = &mut s.step {
                            i.replying_to = Some((chat, reply_info.clone()));
                            i.editing_message = None;
                            i.selected_message = None;
                            tx.focus(field_key(chat), true);
                        }
                    },
                ));
            }
            if !m.text.is_empty() {
                let copy_text = m.text.to_string();
                ctx_actions = ctx_actions.child(self.icon_button(
                    format!("copy-{chat}-{id}"),
                    "Copy message",
                    IconKind::Copy,
                    false,
                    false,
                    true,
                    move |s, tx| {
                        tx.copy(copy_text.clone());
                        if let Step::Ready(i) = &mut s.step {
                            i.copied_msg = Some((chat, id));
                        }
                    },
                ));
                if copied {
                    ctx_actions = ctx_actions.child(
                        self.copy("Copied", 13.0, 400.0, self.muted)
                            .key("copied")
                            .live_region(LiveRegion::Polite),
                    );
                }
            }
            if m.outgoing && !m.pending && !m.failed && !m.text.is_empty() && can_send {
                let edit_text = m.text.to_string();
                ctx_actions = ctx_actions
                    .child(self.icon_button(
                        format!("edit-{chat}-{id}"),
                        "Edit message",
                        IconKind::Edit,
                        false,
                        false,
                        true,
                        move |s, tx| {
                            if let Step::Ready(i) = &mut s.step {
                                i.editing_message = Some((chat, id));
                                i.deleting_message = None;
                                i.draft.text = edit_text.clone();
                                tx.focus(field_key(chat), true);
                            }
                        },
                    ))
                    .child(self.icon_button(
                        format!("delete-{chat}-{id}"),
                        "Delete message",
                        IconKind::Delete,
                        false,
                        false,
                        true,
                        move |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.deleting_message = Some((chat, id));
                            }
                        },
                    ));
            }
            group = group.child(ctx_actions);
        }
        let bubble_row = if m.outgoing {
            row().w_full().justify_end().child(group)
        } else {
            row().w_full().child(group)
        };
        let mut wrapper = col()
            .w_full()
            .px(16.0)
            .pt(if n == 0 {
                12.0
            } else if same {
                4.0
            } else {
                density.speaker_gap()
            })
            .pb(if n + 1 == messages.len() { 12.0 } else { 0.0 });
        if m.date > 0 && (n == 0 || day_key(messages[n - 1].date) != day_key(m.date)) {
            wrapper = wrapper.child(
                row().w_full().center().py(6.0).child(
                    self.copy(
                        format_divider_date(m.date, now_unix()),
                        12.0,
                        600.0,
                        self.muted,
                    )
                    .key("date-divider"),
                ),
            );
        }
        wrapper.child(bubble_row)
    }

    fn composer(self, i: &Inbox, c: &Chat, width: f32, send_shortcut: SendShortcut) -> El {
        let id = c.id;
        let mut composer = col().key("reply").w_full().child(self.hline());
        if i.snapshot.detached {
            composer = composer.child(
                row()
                    .key("jump-latest")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .child(
                        self.copy("Viewing older messages", 13.0, 400.0, self.muted)
                            .grow(1.0),
                    )
                    .child(self.icon_text_button(
                        "Jump to latest",
                        "Jump to latest",
                        "Latest",
                        IconKind::Latest,
                        false,
                        move |s, tx| {
                            s.request(Request::Latest(id));
                            tx.scroll_to_bottom_instant(timeline_key(id));
                        },
                    )),
            );
        }
        if let Some((del_chat, del_id)) = i.deleting_message
            && del_chat == id
        {
            composer = composer.child(
                row()
                    .key("delete-confirm")
                    .w_full()
                    .px(16.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .flex_wrap()
                    .on_escape(|s: &mut Login, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.deleting_message = None;
                        }
                    })
                    .child(
                        self.copy("Delete this message?", 13.0, 600.0, self.ink)
                            .grow(1.0),
                    )
                    .child(
                        self.button_with_key("Confirm delete", "Confirm", true, move |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.deleting_message = None;
                                i.selected_message = None;
                            }
                            s.request(Request::Delete {
                                chat: del_chat,
                                message: del_id,
                            });
                        }),
                    )
                    .child(
                        self.button_with_key("Cancel delete", "Cancel", true, |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.deleting_message = None;
                            }
                        }),
                    ),
            );
        }
        if i.editing_message.is_some_and(|(c_id, _)| c_id == id) {
            composer = composer.child(
                row()
                    .key("editing-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .on_escape(Login::cancel_edit)
                    .child(
                        self.copy("Editing message", 13.0, 600.0, self.teal)
                            .grow(1.0),
                    )
                    .child(self.icon_button(
                        "Cancel edit",
                        "Cancel edit",
                        IconKind::Close,
                        false,
                        false,
                        true,
                        Login::cancel_edit,
                    )),
            );
        }
        if let Some((reply_chat, ref info)) = i.replying_to
            && reply_chat == id
        {
            composer = composer.child(
                row()
                    .key("replying-banner")
                    .w_full()
                    .px(16.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .child(
                        col()
                            .w(2.0)
                            .h(18.0 * self.scale)
                            .fill(Color::srgb(self.teal)),
                    )
                    .child(
                        self.copy(
                            format!("Replying to {}: {}", info.sender, info.snippet),
                            13.0,
                            500.0,
                            self.teal,
                        )
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                    )
                    .child(self.icon_button(
                        "cancel-reply",
                        "Cancel reply",
                        IconKind::Close,
                        false,
                        false,
                        true,
                        |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.replying_to = None;
                            }
                        },
                    )),
            );
        }
        if let Some(error) = i.error {
            composer = composer.child(
                self.hint(error)
                    .key("composer-error")
                    .px(16.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let char_count = i.draft.text.chars().count();
        if c.can_send && char_count >= 3500 {
            composer = composer.child(
                self.hint(format!("{char_count} / 4,096"))
                    .key("char-count")
                    .px(16.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let stacked = width < 520.0 * self.scale;
        let mut bar = if stacked { col() } else { row().center_y() }
            .key("composer")
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(8.0);
        let mut actions = row().key("composer-actions").gap(8.0).center_y();
        if c.can_document || c.can_photo {
            actions = actions.child(self.icon_button(
                "Attach",
                "Attach",
                IconKind::Attach,
                false,
                false,
                i.choosing.is_none(),
                move |s, _| s.pick(id),
            ));
        }
        if c.can_photo {
            actions = actions.child(self.button_with_key(
                "paste-image-btn",
                "Paste image",
                true,
                move |s, tx| s.paste_image_from_clipboard(id, tx),
            ));
        }
        if c.not_joined {
            return composer.child(
                row()
                    .key("join-chat-bar")
                    .w_full()
                    .px(16.0)
                    .py(10.0)
                    .gap(8.0)
                    .center_y()
                    .child(self.hint("Join this chat to participate.").grow(1.0))
                    .child(
                        self.button_with_key("join-chat-btn", "Join", true, move |s, _| {
                            s.request(Request::JoinChat(id));
                        }),
                    ),
            );
        }
        let closed_topic = i.snapshot.active_topic.is_some_and(|tid| {
            i.snapshot
                .topics
                .iter()
                .any(|t| t.thread_id == tid && t.closed)
        });
        if !c.can_send || closed_topic {
            let notice = if closed_topic {
                "This topic is closed."
            } else if c.kind == ChatKind::Channel {
                "Broadcast channel — read only."
            } else {
                "You can’t send text in this chat."
            };
            let mut ro_bar = bar.child(self.hint(notice).key("read-only").shrink());
            if c.can_send || closed_topic {
                // Keep actions empty when closed topic blocks sends.
            } else {
                ro_bar = ro_bar.child(actions);
            }
            return composer.child(ro_bar);
        }
        let mut field = text_input(
            &i.draft,
            TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale),
        )
        .key(field_key(id))
        .label("Message")
        .placeholder(
            if send_shortcut == SendShortcut::CmdReturnSends {
                "Message (Cmd+Return to send)"
            } else {
                "Message"
            },
            Color::srgb(self.muted),
        )
        .color(Color::srgb(self.ink))
        .w_full()
        .wrap()
        .on_edit_opt(move |s: &mut Login| match &mut s.step {
            Step::Ready(i) if i.selected == Some(id) && i.snapshot.active == Some(id) => {
                Some(&mut i.draft)
            }
            _ => None,
        })
        .on_key_preview(move |s: &mut Login, key, tx| {
            if send_shortcut == SendShortcut::CmdReturnSends && matches!(key.key, Key::Enter) {
                if key.mods.cmd && !key.mods.ctrl && !key.mods.alt {
                    s.submit_message(id, tx);
                    return true;
                }
                if !key.mods.ctrl && !key.mods.alt {
                    if let Step::Ready(i) = &mut s.step
                        && !i.draft.is_composing()
                    {
                        i.draft.insert("\n");
                    }
                    return true;
                }
            }
            if matches!(&key.key, Key::Text(t) if !t.is_empty())
                && !key.mods.cmd
                && s.inbox()
                    .and_then(|i| i.active(id))
                    .is_some_and(|c| c.can_send)
            {
                s.request(Request::Typing(id));
            }
            false
        });
        if send_shortcut == SendShortcut::ReturnSends {
            field = field.on_submit(move |s: &mut Login, tx| s.submit_message(id, tx));
        }
        let input = col()
            .key("input")
            .shrink()
            .padding(11.0)
            .min_h(44.0)
            .radius(8.0)
            .fill(Color::srgb(self.side))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(auto_grow(field, 1, 5));
        actions = actions.child(self.icon_button(
            "Send",
            "Send",
            IconKind::Send,
            true,
            false,
            !i.draft.text.trim().is_empty(),
            move |s, tx| s.submit_message(id, tx),
        ));
        bar = bar.child(if stacked {
            input.w_full()
        } else {
            input.grow(1.0)
        });
        bar = bar.child(actions);
        composer.child(bar)
    }

    fn confirm(self, c: &Chat, f: &FileChoice) -> El {
        let id = c.id;
        let filename = plain_name(&f.path.file_name().unwrap_or_default().to_string_lossy());
        col()
            .key("confirm")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_escape(Login::cancel_file)
            .padding(16.0)
            .gap(12.0)
            .child(self.copy("Send attachment?", 18.0, 600.0, self.ink))
            .child(
                self.copy(
                    format!("To: {}", plain_name(&c.title)),
                    15.0,
                    600.0,
                    self.ink,
                )
                .w_full()
                .wrap_anywhere()
                .shrink(),
            )
            .child(
                self.copy(format!("File: {filename}"), 15.0, 400.0, self.ink)
                    .w_full()
                    .wrap_anywhere()
                    .shrink(),
            )
            .child(self.hint(format!(
                "{}. Photos: JPEG or PNG up to 10 MiB. Documents: up to 20 MiB.",
                format_bytes(f.bytes)
            )))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .flex_wrap()
                    .child(self.button("Cancel", true, Login::cancel_file))
                    .child(
                        self.button("Send photo", f.photo && c.can_photo, move |s, tx| {
                            s.attach(id, true, tx)
                        }),
                    )
                    .child(self.button("Send document", c.can_document, move |s, tx| {
                        s.attach(id, false, tx)
                    })),
            )
    }

    fn attachment_viewer(self, v: &AttachmentView, viewer_copied: bool) -> El {
        let title = v
            .file_name
            .as_deref()
            .map(plain_name)
            .unwrap_or_else(|| plain_name(&v.label));
        let mut meta_parts = vec![plain_name(&v.label)];
        if let Some(mime) = &v.mime_type {
            meta_parts.push(plain_name(mime));
        }
        meta_parts.push(format_bytes(v.size));
        if let Some((w, h)) = v.dimensions {
            meta_parts.push(format!("{w}×{h}"));
        }
        let mut header = row()
            .key("viewer-header")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .child(
                self.copy(title, 16.0, 650.0, self.ink)
                    .key("viewer-title")
                    .grow(1.0)
                    .shrink()
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .max_lines(2),
            );
        if let Preview::Text { content, .. } = &v.preview {
            let text_to_copy = content.clone();
            if viewer_copied {
                header = header.child(
                    self.copy("Copied", 13.0, 400.0, self.muted)
                        .key("viewer-copied")
                        .live_region(LiveRegion::Polite),
                );
            }
            header = header.child(self.icon_button(
                "Copy attachment text",
                "Copy text",
                IconKind::Copy,
                false,
                false,
                true,
                move |s, tx| {
                    tx.copy(text_to_copy.clone());
                    if let Step::Ready(i) = &mut s.step {
                        i.viewer_copied = true;
                    }
                },
            ));
        }
        header = header.child(self.icon_button(
            "Close viewer",
            "Close",
            IconKind::Close,
            false,
            false,
            true,
            Login::close_viewer,
        ));
        let mut body = col()
            .key("viewer-body")
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .selection_group(true)
            .child(
                self.copy(meta_parts.join(" · "), 13.0, 400.0, self.muted)
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap(),
            );
        match &v.preview {
            Preview::Text { content, truncated } => {
                body = body.child(
                    col()
                        .w_full()
                        .padding(12.0)
                        .radius(8.0)
                        .fill(Color::srgb(self.side))
                        .border(1.0, Color::srgb(self.divider))
                        .child(
                            text(content.clone())
                                .font(
                                    TextStyle::new(13.0 * self.scale, 400.0)
                                        .family(rune::Family::Named("ui-monospace"))
                                        .lh(18.0 * self.scale),
                                )
                                .color(Color::srgb(self.ink))
                                .selectable(true)
                                .selection_color(self.selection_fill())
                                .wrap()
                                .key("viewer-text"),
                        ),
                );
                if *truncated {
                    body = body.child(self.hint("Preview truncated to first 16 KiB."));
                }
            }
            Preview::Image {
                width,
                height,
                rgba,
            } => {
                let px = Pixels::from_rgba(*width, *height, rgba.clone());
                let max_w = 560.0 * self.scale;
                let max_h = 420.0 * self.scale;
                let ratio = (max_w / (*width).max(1) as f32)
                    .min(max_h / (*height).max(1) as f32)
                    .min(1.0);
                let disp_w = ((*width as f32) * ratio).max(48.0);
                let disp_h = ((*height as f32) * ratio).max(48.0);
                body = body.child(
                    row()
                        .key("viewer-image")
                        .radius(10.0)
                        .border(1.0, Color::srgb(self.divider))
                        .fill(Color::srgb(self.side))
                        .child(
                            row()
                                .size(disp_w, disp_h)
                                .pixels_fit(&px, SurfaceFit::Fit)
                                .label("Attachment image preview"),
                        ),
                );
            }
            Preview::Binary => {
                body = body.child(
                    self.hint(
                        "Binary file preview not available. Use Reveal in Finder to inspect.",
                    )
                    .key("viewer-binary"),
                );
            }
            Preview::Unreadable => {
                body = body.child(
                    self.hint("Couldn’t read this saved file.")
                        .key("viewer-unreadable"),
                );
            }
        }
        if let Some(saved_path) = v.saved_path.clone()
            && is_safe_download_path(&saved_path)
        {
            body = body.child(
                row().child(
                    self.button("Reveal in Finder", true, move |_, _| {
                        let _ = reveal_in_finder(&saved_path);
                    })
                    .key("viewer-reveal"),
                ),
            );
        }
        col()
            .key("attachment-viewer")
            .grow(1.0)
            .shrink()
            .h_full()
            .on_escape(Login::close_viewer)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
    }

    fn info_panel(self, i: &Inbox, c: &Chat, narrow: bool) -> El {
        let id = c.id;
        let is_pinned = i.pinned.contains(&id);
        let header = row()
            .key("info-header")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .child(
                self.copy("Chat Info", 16.0, 650.0, self.ink)
                    .key("info-title")
                    .grow(1.0),
            )
            .child(self.icon_button(
                "Close info",
                "Close",
                IconKind::Close,
                false,
                false,
                true,
                Login::close_info,
            ));
        let mut status_parts = vec![Some(c.kind.label())];
        let member_label = (c.member_count > 0).then(|| {
            if c.kind == ChatKind::Channel {
                format!("{} subscribers", c.member_count)
            } else {
                format!("{} members", c.member_count)
            }
        });
        if let Some(m) = member_label.as_deref() {
            status_parts.push(Some(m));
        }
        let topic_label = c
            .is_forum
            .then(|| format!("{} topics", i.snapshot.topics.len()));
        if let Some(t) = topic_label.as_deref() {
            status_parts.push(Some(t));
        }
        status_parts.extend([
            if c.muted { Some("Muted") } else { None },
            if c.unread > 0 {
                Some("Unread messages")
            } else {
                None
            },
            if c.can_send {
                Some("Can send")
            } else {
                Some("Read-only")
            },
        ]);
        let status_line: String = status_parts
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let mut info_actions = row()
            .gap(8.0)
            .flex_wrap()
            .child(self.button_with_key(
                "Info pin",
                if is_pinned { "Unpin" } else { "Pin" },
                true,
                move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && !i.pinned.remove(&id)
                    {
                        i.pinned.insert(id);
                    }
                },
            ))
            .child(self.button_with_key("Info find", "Find", true, |s, tx| {
                if let Step::Ready(i) = &mut s.step {
                    i.info_open = false;
                    i.find_open = true;
                    tx.focus_when_shown("find-in-chat", true);
                }
            }));
        if matches!(
            c.kind,
            ChatKind::Group | ChatKind::Forum | ChatKind::Channel
        ) {
            if i.confirm_leave == Some(id) {
                info_actions = info_actions
                    .child(self.button_with_key(
                        "confirm-leave-btn",
                        "Confirm leave",
                        true,
                        move |s, tx| {
                            if let Step::Ready(i) = &mut s.step {
                                i.confirm_leave = None;
                                i.info_open = false;
                            }
                            s.select(None, tx);
                            s.request(Request::LeaveChat(id));
                        },
                    ))
                    .child(
                        self.button_with_key("cancel-leave-btn", "Cancel", true, |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.confirm_leave = None;
                            }
                        }),
                    );
            } else {
                info_actions = info_actions.child(self.button_with_key(
                    "leave-chat-btn",
                    "Leave chat",
                    true,
                    move |s, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.confirm_leave = Some(id);
                        }
                    },
                ));
            }
        }
        let mut body = col()
            .key("info-body")
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .child(
                self.copy(plain_name(&c.title), 16.0, 650.0, self.ink)
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap(),
            )
            .child(self.copy(status_line, 13.0, 400.0, self.muted).wrap())
            .child(info_actions)
            .child(self.hline())
            .child(self.copy("Shared files", 14.0, 600.0, self.ink));
        let mut shared_count = 0usize;
        for m in &i.snapshot.messages {
            if let Some(file) = &m.attachment {
                shared_count += 1;
                let msg_id = m.id;
                let action = match file.status {
                    Transfer::Saved => self.icon_button(
                        format!("info-view-{id}-{msg_id}"),
                        "View",
                        IconKind::View,
                        false,
                        false,
                        true,
                        move |s, tx| s.open_viewer(id, msg_id, tx),
                    ),
                    Transfer::Available if file.size <= 20 * MIB => self.icon_button(
                        format!("info-dl-{id}-{msg_id}"),
                        "Download",
                        IconKind::Download,
                        false,
                        false,
                        true,
                        move |s, _| {
                            if s.inbox().and_then(|i| i.active(id)).is_some() {
                                s.request(Request::Download {
                                    chat: id,
                                    message: msg_id,
                                });
                            }
                        },
                    ),
                    Transfer::Downloading => self.copy("Downloading…", 12.0, 400.0, self.muted),
                    _ => self.copy("Unavailable", 12.0, 400.0, self.muted),
                };
                body = body.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            self.copy(attachment_summary(file), 13.0, 400.0, self.ink)
                                .grow(1.0)
                                .shrink()
                                .wrap(),
                        )
                        .child(action),
                );
            }
        }
        if shared_count == 0 {
            body = body.child(self.hint("No shared files in loaded messages."));
        }
        let panel = col()
            .key("info-panel")
            .h_full()
            .fill(Color::srgb(self.side))
            .on_escape(Login::close_info)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            );
        if narrow {
            panel.grow(1.0).shrink()
        } else {
            panel.w(280.0)
        }
    }

    fn topic_row(self, chat_id: i64, topic: &ForumTopic) -> El {
        let tid = topic.thread_id;
        let mut badge_parts = Vec::new();
        if topic.is_general {
            badge_parts.push("General");
        }
        if topic.closed {
            badge_parts.push("Closed");
        }
        if topic.pinned {
            badge_parts.push("Pinned");
        }
        let mut line1 = row().w_full().gap(6.0).center_y().child(
            self.copy(plain_name(&topic.name), 14.0, 600.0, self.ink)
                .grow(1.0)
                .shrink()
                .truncate(),
        );
        if !badge_parts.is_empty() {
            line1 = line1.child(self.copy(badge_parts.join(" · "), 11.0, 500.0, self.muted));
        }
        if topic.last_date > 0 {
            line1 = line1.child(self.copy(
                format_sidebar_date(topic.last_date, now_unix()),
                12.0,
                400.0,
                self.muted,
            ));
        }
        let mut line2 = row().w_full().gap(6.0).center_y().child(
            self.copy(
                if topic.preview.is_empty() {
                    "No messages yet.".to_owned()
                } else {
                    plain_name(&topic.preview)
                },
                13.0,
                400.0,
                self.muted,
            )
            .grow(1.0)
            .shrink()
            .truncate(),
        );
        if topic.unread > 0 {
            line2 = line2.child(
                row()
                    .key("topic-unread")
                    .px(6.0)
                    .min_h(18.0)
                    .center()
                    .radius(9.0)
                    .fill(Color::srgb(self.teal))
                    .child(self.copy(topic.unread.to_string(), 11.0, 600.0, self.paper)),
            );
        }
        col()
            .key(topic_key(chat_id, tid))
            .role("button")
            .label(format!("Open topic {}", plain_name(&topic.name)))
            .w_full()
            .min_h(56.0)
            .px(12.0)
            .py(8.0)
            .gap(2.0)
            .radius(8.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .hover(Color::srgb(self.teal).alpha(0.08))
            .on_press(move |s: &mut Login, tx: &mut Tx| s.open_topic(chat_id, tid, tx))
            .child(line1)
            .child(line2)
    }

    fn url_confirm_view(self, url: &str) -> El {
        let confirmed = url.to_owned();
        col()
            .key("url-confirm")
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .on_escape(|s: &mut Login, _| s.close_url_confirm())
            .child(self.copy("Open external link?", 18.0, 650.0, self.ink))
            .child(
                self.copy(url.to_owned(), 14.0, 400.0, self.teal)
                    .key("url-confirm-value")
                    .w_full()
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .shrink(),
            )
            .child(
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(self.button("Open", true, move |s, _| {
                        let _ = open_external_url(&confirmed);
                        s.close_url_confirm();
                    }))
                    .child(self.button("Cancel", true, |s, _| s.close_url_confirm())),
            )
    }

    fn conversation(self, i: &Inbox, narrow: bool, width: f32, settings: AppConfig) -> El {
        let mut pane = col().key("conversation").grow(1.0).shrink().h_full();
        let Some(id) = i.selected else {
            return pane.center().child(
                self.hint("Choose a chat to read its messages.")
                    .key("choose")
                    .padding(16.0),
            );
        };
        pane = pane.on_drop_files(move |s: &mut Login, paths, tx| s.drop_files(id, paths, tx));
        let c = i.active(id);
        let mut controls = row()
            .key("history-controls")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(6.0)
            .flex_wrap()
            .center_y();
        if narrow || c.is_none() {
            controls = controls.child(self.icon_text_button(
                "Chats",
                "Chats",
                "Chats",
                IconKind::Back,
                false,
                |s, tx| s.select(None, tx),
            ));
        }
        let title = i
            .snapshot
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map(|chat| plain_name(&chat.title));
        if let Some(title) = title {
            controls = controls.child(
                self.copy(title, 16.0, 650.0, self.ink)
                    .key("title")
                    .grow(1.0)
                    .shrink()
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .max_lines(2),
            );
        }
        let Some(c) = c else {
            let status = opening_status(i.snapshot.notice.is_some());
            let opening = col().key("opening").w_full().padding(16.0).gap(4.0);
            return pane
                .child(controls)
                .child(self.hline())
                .child(opening.child(self.hint(status).live_region(LiveRegion::Polite)));
        };
        let snap = &i.snapshot;
        let is_pinned = i.pinned.contains(&id);
        if c.is_forum && snap.active_topic.is_none() && !snap.viewing_all_messages {
            let mut subtitle_parts = vec!["Community".to_owned()];
            if c.member_count > 0 {
                subtitle_parts.push(format!("{} members", c.member_count));
            }
            if !snap.topics.is_empty() {
                subtitle_parts.push(format!("{} topics", snap.topics.len()));
            }
            controls = controls
                .child(
                    self.button_with_key("all-messages", "All messages", true, move |s, tx| {
                        s.open_all_messages(id, tx)
                    }),
                )
                .child(self.icon_button(
                    "Info",
                    "Info",
                    IconKind::Info,
                    false,
                    i.info_open,
                    true,
                    Login::toggle_info,
                ));
            let mut list_body = col()
                .key("topics-list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .px(12.0)
                .py(8.0)
                .gap(4.0);
            if snap.loading_topics {
                list_body = list_body.child(
                    self.hint("Loading topics…")
                        .key("topics-loading")
                        .px(8.0)
                        .py(6.0),
                );
            } else if snap.topics.is_empty() {
                list_body = list_body.child(
                    self.hint("No topics yet.")
                        .key("topics-empty")
                        .px(8.0)
                        .py(6.0),
                );
            }
            for topic in &snap.topics {
                list_body = list_body.child(self.topic_row(id, topic));
            }
            if snap.more_topics && !snap.loading_topics {
                list_body = list_body.child(row().px(4.0).py(6.0).child(self.button_with_key(
                    "Load more topics",
                    "Load more topics",
                    true,
                    move |s, _| s.request(Request::MoreTopics(id)),
                )));
            }
            return pane
                .child(controls)
                .child(
                    self.hint(subtitle_parts.join(" · "))
                        .key("topics-status")
                        .px(16.0)
                        .pb(6.0)
                        .live_region(LiveRegion::Polite),
                )
                .child(self.hline())
                .child(list_body);
        }
        if let Some(tid) = snap.active_topic {
            let topic_name = snap
                .topics
                .iter()
                .find(|t| t.thread_id == tid)
                .map(|t| plain_name(&t.name))
                .unwrap_or_else(|| "Topic".to_owned());
            let mut topic_bar = row()
                .key("topic-header")
                .w_full()
                .px(16.0)
                .py(4.0)
                .gap(8.0)
                .center_y()
                .child(self.icon_text_button(
                    "back-to-topics",
                    "Back to topics",
                    "Topics",
                    IconKind::Back,
                    false,
                    move |s, tx| s.close_topic(id, tx),
                ))
                .child(
                    self.copy(topic_name, 14.0, 600.0, self.teal)
                        .key("topic-title")
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                );
            if snap.topics.iter().any(|t| t.thread_id == tid && t.closed) {
                topic_bar = topic_bar.child(self.copy("Closed", 12.0, 500.0, self.muted));
            }
            pane = pane
                .on_escape(move |s: &mut Login, tx| s.close_topic(id, tx))
                .child(topic_bar);
        } else if snap.viewing_all_messages && c.is_forum {
            pane = pane.child(
                row()
                    .key("topic-header")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .child(self.icon_text_button(
                        "back-to-topics",
                        "Back to topics",
                        "Topics",
                        IconKind::Back,
                        false,
                        move |s, tx| s.close_topic(id, tx),
                    ))
                    .child(
                        self.copy("All messages", 14.0, 600.0, self.teal)
                            .key("topic-title")
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    ),
            );
        }
        let busy = snap.loading_history;
        controls = controls
            .child(self.icon_button(
                "Older",
                "Older",
                IconKind::Up,
                false,
                false,
                !busy && snap.more_history,
                move |s, _| s.request(Request::Older(id)),
            ))
            .child(self.icon_button(
                "Latest",
                "Latest",
                IconKind::Latest,
                false,
                false,
                true,
                move |s, tx| {
                    s.request(Request::Latest(id));
                    tx.scroll_to_bottom_instant(timeline_key(id));
                },
            ))
            .child(self.icon_button(
                "Pin chat",
                if is_pinned { "Unpin" } else { "Pin" },
                if is_pinned {
                    IconKind::Pinned
                } else {
                    IconKind::Pin
                },
                false,
                is_pinned,
                true,
                move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && !i.pinned.remove(&id)
                    {
                        i.pinned.insert(id);
                    }
                },
            ))
            .child(self.icon_button(
                "Find",
                "Find",
                IconKind::Search,
                false,
                i.find_open,
                true,
                Login::toggle_find,
            ))
            .child(self.icon_button(
                "Info",
                "Info",
                IconKind::Info,
                false,
                i.info_open,
                true,
                Login::toggle_info,
            ));
        let (status, status_color) = if busy {
            ("Loading earlier messages…".into(), self.muted)
        } else if c.typing {
            ("Typing…".into(), self.teal)
        } else if c.kind == ChatKind::Private && !c.status.is_empty() {
            (
                plain_name(&c.status),
                if c.online { self.teal } else { self.muted },
            )
        } else if snap.messages.is_empty() && snap.notice.is_none() && c.can_send {
            (
                "No messages yet. Write the first message below.".into(),
                self.muted,
            )
        } else {
            (
                format!("{} messages loaded", snap.messages.len()),
                self.muted,
            )
        };
        pane = pane
            .child(controls)
            .child(
                self.copy(status, 13.0, 400.0, status_color)
                    .key("history-status")
                    .px(16.0)
                    .pb(6.0)
                    .w_full()
                    .wrap()
                    .live_region(LiveRegion::Polite),
            )
            .child(self.hline());
        if let Some((from_chat, msg_id, ref snippet)) = i.forwarding {
            let targets: Vec<(i64, String)> = i
                .snapshot
                .chats
                .iter()
                .filter(|c| c.can_send)
                .take(8)
                .map(|c| (c.id, plain_name(&c.title)))
                .collect();
            let mut picker = col()
                .key("forward-picker")
                .w_full()
                .padding(16.0)
                .gap(8.0)
                .on_escape(|s: &mut Login, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.forwarding = None;
                    }
                })
                .child(self.copy("Forward message to…", 16.0, 650.0, self.ink))
                .child(
                    self.hint(plain_name(snippet))
                        .key("forward-snippet")
                        .shrink(),
                );
            for (to_id, to_title) in targets {
                picker = picker.child(
                    row()
                        .key(format!("forward-to-{to_id}"))
                        .role("button")
                        .label(format!("Forward to {to_title}"))
                        .w_full()
                        .min_h(44.0)
                        .px(12.0)
                        .center_y()
                        .radius(8.0)
                        .fill(Color::srgb(self.side))
                        .border(1.0, Color::srgb(self.divider))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .hover(Color::srgb(self.teal).alpha(0.08))
                        .on_press(move |s: &mut Login| {
                            if let Step::Ready(i) = &mut s.step {
                                i.forwarding = None;
                            }
                            s.request(Request::Forward {
                                from_chat,
                                message_id: msg_id,
                                to_chat: to_id,
                            });
                        })
                        .child(self.copy(to_title, 14.0, 500.0, self.ink)),
                );
            }
            picker = picker.child(row().child(self.button("Cancel", true, |s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.forwarding = None;
                }
            })));
            return pane.child(picker);
        }
        if let Some(url) = &i.confirm_url {
            return pane.child(self.url_confirm_view(url));
        }
        if let Some(f) = &i.file {
            return pane.child(self.confirm(c, f));
        }
        if let Some(v) = &i.viewing_attachment {
            return pane.child(self.attachment_viewer(v, i.viewer_copied));
        }
        if let Some(pinned) = &snap.pinned_message {
            let pinned_id = pinned.message_id;
            let snippet = format!("Pinned · {}", plain_name(&pinned.snippet));
            pane = pane
                .child(
                    row()
                        .key("pinned-banner")
                        .role("button")
                        .label(format!(
                            "Jump to pinned message: {}",
                            plain_name(&pinned.snippet)
                        ))
                        .w_full()
                        .min_h(40.0)
                        .px(16.0)
                        .py(6.0)
                        .gap(8.0)
                        .center_y()
                        .fill(Color::srgb(self.side))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                        .hover(Color::srgb(self.teal).alpha(0.08))
                        .on_press(move |s: &mut Login, tx: &mut Tx| {
                            s.jump_to_message(id, pinned_id, tx);
                        })
                        .child(
                            col()
                                .w(2.0)
                                .h(18.0 * self.scale)
                                .fill(Color::srgb(self.teal)),
                        )
                        .child(
                            self.copy(snippet, 13.0, 500.0, self.ink)
                                .grow(1.0)
                                .shrink()
                                .truncate(),
                        ),
                )
                .child(self.hline());
        }
        let find_matches = if i.find_open {
            i.find_matches(id)
        } else {
            Vec::new()
        };
        let active_match = if i.find_open && !find_matches.is_empty() {
            Some(find_matches[i.find_active % find_matches.len()])
        } else {
            None
        };
        if i.find_open {
            let find_query_empty = i.find.text.trim().is_empty();
            let count_text = if find_query_empty {
                String::new()
            } else if find_matches.is_empty() {
                "No matches".to_owned()
            } else {
                format!(
                    "{} of {}",
                    (i.find_active % find_matches.len()) + 1,
                    find_matches.len()
                )
            };
            let find_field = text_input(
                &i.find,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("find-in-chat")
            .label("Find in chat")
            .placeholder("Find in chat", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .w_full()
            .on_edit_opt(|s: &mut Login| match &mut s.step {
                Step::Ready(i) => {
                    i.find_active = 0;
                    Some(&mut i.find)
                }
                _ => None,
            })
            .on_escape(Login::close_find)
            .on_submit(move |s: &mut Login, tx| {
                if s.inbox().is_some_and(|i| !i.find.is_composing()) {
                    s.step_find(id, true, tx);
                }
            });
            let find_box = row()
                .key("find-box")
                .grow(1.0)
                .shrink()
                .min_h(44.0)
                .px(10.0)
                .center_y()
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider))
                .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                .child(find_field);
            let mut find_bar = row()
                .key("find-bar")
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(6.0)
                .center_y()
                .flex_wrap()
                .on_escape(Login::close_find)
                .child(find_box);
            if !count_text.is_empty() {
                find_bar = find_bar.child(
                    self.copy(count_text, 13.0, 400.0, self.muted)
                        .key("find-count")
                        .live_region(LiveRegion::Polite),
                );
            }
            let has_matches = !find_matches.is_empty();
            find_bar = find_bar
                .child(self.icon_button(
                    "Find prev",
                    "Prev",
                    IconKind::Up,
                    false,
                    false,
                    has_matches,
                    move |s, tx| s.step_find(id, false, tx),
                ))
                .child(self.icon_button(
                    "Find next",
                    "Next",
                    IconKind::Down,
                    false,
                    false,
                    has_matches,
                    move |s, tx| s.step_find(id, true, tx),
                ))
                .child(self.icon_button(
                    "Close find",
                    "Close",
                    IconKind::Close,
                    false,
                    false,
                    true,
                    Login::close_find,
                ));
            pane = pane.child(find_bar).child(self.hline());
        }
        let can_send = c.can_send;
        let density = settings.density;
        let selected_message = i.selected_message;
        let highlighted_message = i.highlighted_message;
        pane.child(
            col()
                .key(timeline_key(id))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .focusable(true)
                .tab_always(true)
                .label("Messages")
                .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                .scroll(ScrollSpec::stick_bottom())
                .maintain_visible_content_position(MaintainVisibleContentPosition::follow_bottom(
                    4.0,
                ))
                .child(
                    col()
                        .key("message-rows")
                        .w_full()
                        .selection_group(true)
                        .virtual_rows(
                            snap.messages.len(),
                            52.0 * self.scale,
                            move |s: &Login, n| {
                                message_key(id, s.inbox().unwrap().snapshot.messages[n].id).into()
                            },
                            move |s, n| {
                                let inbox = s.inbox().unwrap();
                                let msg_id = inbox.snapshot.messages[n].id;
                                let thumb = inbox.snapshot.messages[n]
                                    .attachment
                                    .as_ref()
                                    .and_then(|a| {
                                        let is_img = a.label.as_ref() == "Photo"
                                            || a.mime_type
                                                .as_deref()
                                                .is_some_and(|mt| mt.starts_with("image/"));
                                        if !is_img {
                                            return None;
                                        }
                                        let p = a.saved_path.as_ref().or(a.local_path.as_ref())?;
                                        inbox.thumbnails.get(p)
                                    });
                                self.message(
                                    id,
                                    can_send,
                                    &inbox.snapshot.messages,
                                    n,
                                    density,
                                    active_match,
                                    selected_message,
                                    highlighted_message,
                                    inbox.copied_msg == Some((id, msg_id)),
                                    thumb,
                                )
                            },
                        )
                        .virtual_rows_version((
                            self.paper,
                            self.scale.to_bits(),
                            density as u8,
                            active_match,
                            selected_message,
                            highlighted_message,
                            i.copied_msg,
                            i.thumbnails.len(),
                            messages_version(&snap.messages),
                        )),
                ),
        )
        .child(self.composer(i, c, width, settings.send_shortcut))
    }
}

impl Inbox {
    pub(super) fn view(&self, cx: &mut Cx<Login>, settings: AppConfig) -> El {
        let dark = settings.appearance.is_dark(cx.system_dark());
        let (paper, ink, muted, teal, side, selected, divider) = if dark {
            (
                0x151b1b, 0xf1f5f4, 0xb1bfbd, 0x71decb, 0x202827, 0x183d38, 0x2d3836,
            )
        } else {
            (
                0xffffff, 0x192322, 0x505d5c, 0x00695f, 0xf3f6f5, 0xd8efeb, 0xd6dfdd,
            )
        };
        let style = Style {
            paper,
            ink,
            muted,
            teal,
            side,
            selected,
            divider,
            scale: cx.system_text_scale() * settings.text_scale.factor(),
        };
        let narrow = cx.window_size().0 < 720.0;
        self.narrow.set(narrow);
        let mut root = col()
            .key("live")
            .w_full()
            .h_full()
            .fill(Color::srgb(paper))
            .on_window_focus(|s: &mut Login, focused, tx| {
                if focused && let Some(chat) = s.inbox().and_then(|i| i.selected) {
                    s.read_visible(chat, tx);
                }
            });
        if let Some(message) = self.snapshot.notice {
            root = root.child(
                style
                    .hint(message)
                    .key("notice")
                    .px(16.0)
                    .py(6.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let mut content = row().key("panes").w_full().grow(1.0).min_h(0.0);
        let show_sidebar =
            !narrow || (!self.settings_open && !self.diagnostics_open && self.selected.is_none());
        let show_main =
            !narrow || self.settings_open || self.diagnostics_open || self.selected.is_some();
        let win_w = cx.window_size().0;
        let rail_w = if narrow { 52.0 } else { 56.0 };
        let list_w = settings.sidebar_width.width().min(win_w * 0.42);
        let sidebar_total_w = rail_w + 1.0 + list_w;
        if show_sidebar {
            content = content.child(style.sidebar(self, narrow, list_w, settings));
        }
        if !narrow {
            content = content.child(style.vline());
        }
        let show_drawer = self.info_open && win_w >= 960.0;
        let show_info_full = self.info_open && win_w < 960.0;
        if show_main {
            if self.diagnostics_open {
                let diag_w = win_w - if narrow { 0.0 } else { sidebar_total_w + 1.0 };
                content = content.child(style.diagnostics_view(self, settings, diag_w));
            } else if self.settings_open {
                content = content.child(style.settings_view(self, settings));
            } else if show_info_full
                && let Some(id) = self.selected
                && let Some(c) = self.active(id)
            {
                content = content.child(style.info_panel(self, c, true));
            } else {
                content = content.child(style.conversation(
                    self,
                    narrow,
                    win_w
                        - if narrow {
                            0.0
                        } else {
                            sidebar_total_w + 1.0 + if show_drawer { 281.0 } else { 0.0 }
                        },
                    settings,
                ));
                if show_drawer
                    && let Some(id) = self.selected
                    && let Some(c) = self.active(id)
                {
                    content = content
                        .child(style.vline())
                        .child(style.info_panel(self, c, false));
                }
            }
        }
        root.child(content)
    }
}
