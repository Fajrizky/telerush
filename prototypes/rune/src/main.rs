#![deny(unsafe_code)]

mod login;

#[path = "../../../native/tdlib/probe.rs"]
mod probe;

use rune::{
    AppSpec, Color, Cx, El, Key, KeyEvent, Link, LinkPaint, LiveRegion, Pixels, PopupItem,
    PopupMenu, ScrollAnchor, ScrollSpec, Span, TextEdit, TextStyle, Tx, auto_grow, col, rich, row,
    text, text_input,
};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use telerush_fixtures::{
    CHAT_COUNT, MAX_WINDOW, MESSAGES_PER_CHAT as HISTORY, chat_title, message,
};
use telerush_rune::diagnostics::{self, Diagnostics};
use telerush_rune::icons::{self, IconKind};
use telerush_rune::settings::{
    AppConfig, Appearance, Density, SendShortcut, SidebarWidth, TextScale,
};

// Darwin <sys/fcntl.h>: reject symlinks in any path component at open time.
#[cfg(target_os = "macos")]
const O_NOFOLLOW_ANY: i32 = 0x20000000;
#[cfg(all(unix, not(target_os = "macos")))]
const O_NOFOLLOW_ANY: i32 = 0x20000;
const MAX_DROP_BYTES: u64 = 20 * 1024 * 1024;
const INFO_DRAWER_BREAKPOINT: f32 = 960.0;

const DEMO_NOTICE: &str = "Local demo. Messages disappear when you quit.";
const EMPTY_SELECTION: &str = "Choose a chat to read its messages.";
const EMPTY_CHAT: &str = "No messages yet. Write the first message below.";
const NARROW_BREAKPOINT: f32 = 720.0;
const COMPOSER_STACK_WIDTH: f32 = 520.0;
const MAX_BUBBLE_WIDTH: f32 = 560.0;
const MAX_MESSAGE_CHARS: usize = 4_096;
const CHAR_COUNTER_THRESHOLD: usize = 3_500;
const TOO_LONG_ERROR: &str = "Shorten the message to 4,096 characters or fewer.";
const MAX_PREVIEW_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DemoAttachment {
    file_name: String,
    mime_type: String,
    size: usize,
    dimensions: Option<(u32, u32)>,
    text_preview: Option<String>,
}

fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[Preview truncated at 16 KiB]", &s[..end])
}

fn fixture_attachment(chat: usize, index: usize) -> Option<DemoAttachment> {
    if index == HISTORY - 10 {
        let body = format!(
            "TeleRush demo notes for Chat {chat}\n\n- Local fixture history stays in memory.\n- Closing the app clears sent messages.\n- Use Find to search within the current page.\n"
        );
        let preview = truncate_utf8_bytes(&body, MAX_PREVIEW_BYTES);
        Some(DemoAttachment {
            file_name: "notes.txt".to_owned(),
            mime_type: "text/plain".to_owned(),
            size: body.len(),
            dimensions: None,
            text_preview: Some(preview),
        })
    } else if index == HISTORY - 6 {
        let body = format!(
            "{{\n  \"chat\": {chat},\n  \"mode\": \"local-demo\",\n  \"max_window\": {MAX_WINDOW},\n  \"persistent\": false\n}}\n"
        );
        let preview = truncate_utf8_bytes(&body, MAX_PREVIEW_BYTES);
        Some(DemoAttachment {
            file_name: "settings.json".to_owned(),
            mime_type: "application/json".to_owned(),
            size: body.len(),
            dimensions: None,
            text_preview: Some(preview),
        })
    } else if index == HISTORY - 3 {
        Some(DemoAttachment {
            file_name: "wireframe.png".to_owned(),
            mime_type: "image/png".to_owned(),
            size: 48_200,
            dimensions: Some((1280, 720)),
            text_preview: None,
        })
    } else {
        None
    }
}

fn msg_day_offset(index: usize) -> i64 {
    if index >= HISTORY || index >= HISTORY - 4 {
        0
    } else if index >= HISTORY - 16 {
        -1
    } else {
        -2 - (((HISTORY - 16 - index) / 64) as i64)
    }
}

fn format_demo_date(day_offset: i64) -> String {
    match day_offset {
        0 => "Today".to_owned(),
        -1 => "Yesterday".to_owned(),
        offset => {
            // Fixed synthetic anchor: 2026-12-28 (offline deterministic demo clock).
            let day_of_dec = 28 + offset;
            if day_of_dec >= 1 {
                format!("Dec {day_of_dec}, 2026")
            } else {
                format!("{} days ago", -offset)
            }
        }
    }
}

fn msg_time(index: usize) -> String {
    if index >= HISTORY {
        let minute = (15 + (index - HISTORY)) % 60;
        let hour = (14 + (15 + (index - HISTORY)) / 60) % 24;
        return format!("{hour:02}:{minute:02}");
    }
    let bucket_pos = if index >= HISTORY - 4 {
        index - (HISTORY - 4)
    } else if index >= HISTORY - 16 {
        index - (HISTORY - 16)
    } else {
        index % 120
    };
    let minutes = 9 * 60 + (bucket_pos * 7) % (12 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn demo_initial_unread(chat: usize) -> usize {
    if chat > 0 && (chat % 4 == 1 || chat % 7 == 3) {
        (chat % 5) + 1
    } else {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReplyQuote {
    sender: String,
    snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SentMessage {
    text: String,
    reply_to: Option<ReplyQuote>,
    attachment: Option<DemoAttachment>,
}

fn make_snippet(body: &str) -> String {
    let flat: String = body
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let trimmed = flat.trim();
    if trimmed.chars().count() <= 72 {
        trimmed.to_owned()
    } else {
        let mut s: String = trimmed.chars().take(71).collect();
        s.push('…');
        s
    }
}

fn procedural_wireframe_pixels(dark: bool) -> Pixels {
    let w: usize = 320;
    let h: usize = 180;
    let bg = if dark {
        [0x15, 0x1b, 0x1b, 0xff]
    } else {
        [0xf3, 0xf6, 0xf5, 0xff]
    };
    let line = if dark {
        [0x71, 0xde, 0xcb, 0xff]
    } else {
        [0x00, 0x69, 0x5f, 0xff]
    };
    let muted = if dark {
        [0x2d, 0x38, 0x36, 0xff]
    } else {
        [0xd6, 0xdf, 0xdd, 0xff]
    };
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let border = x < 2 || x >= w - 2 || y < 2 || y >= h - 2;
            let sidebar = x == 90;
            let header = x > 90 && y == 36;
            let composer = x > 90 && y == h - 34;
            let bubble_l = (108..210).contains(&x) && (54..80).contains(&y);
            let bubble_r = (176..300).contains(&x) && (94..122).contains(&y);
            let px = if border {
                muted
            } else if sidebar || header || composer {
                muted
            } else if bubble_r {
                line
            } else if bubble_l {
                muted
            } else {
                bg
            };
            rgba.extend_from_slice(&px);
        }
    }
    Pixels::from_rgba(w as u32, h as u32, rgba)
}

enum RichBlock {
    Text(String),
    CodeBlock(String),
}

enum InlineSpan {
    Plain(String),
    Code(String),
    Url(String),
}

fn parse_rich_blocks(input: &str) -> Vec<RichBlock> {
    let mut blocks = Vec::new();
    let mut rest = input;
    while let Some(start) = rest.find("```") {
        let before = &rest[..start];
        if !before.is_empty() {
            blocks.push(RichBlock::Text(before.trim_end_matches('\n').to_owned()));
        }
        let after_open = &rest[start + 3..];
        let code_body = after_open.strip_prefix('\n').unwrap_or(after_open);
        if let Some(end) = code_body.find("```") {
            let code = code_body[..end].trim_end_matches('\n');
            blocks.push(RichBlock::CodeBlock(code.to_owned()));
            rest = code_body[end + 3..]
                .strip_prefix('\n')
                .unwrap_or(&code_body[end + 3..]);
        } else {
            blocks.push(RichBlock::Text(rest[start..].to_owned()));
            return blocks;
        }
    }
    if !rest.is_empty() {
        blocks.push(RichBlock::Text(rest.to_owned()));
    }
    blocks
}

fn parse_inline_spans(input: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'`'
            && let Some(rel_end) = input[i + 1..].find('`')
            && rel_end > 0
        {
            if !plain.is_empty() {
                spans.push(InlineSpan::Plain(std::mem::take(&mut plain)));
            }
            let code = &input[i + 1..i + 1 + rel_end];
            spans.push(InlineSpan::Code(code.to_owned()));
            i += rel_end + 2;
            continue;
        }
        if input[i..].starts_with("https://") || input[i..].starts_with("http://") {
            let rest = &input[i..];
            let end = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, ')' | ']' | '"' | '\'' | '<' | '>')
                })
                .unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            if url.len() > 8 {
                if !plain.is_empty() {
                    spans.push(InlineSpan::Plain(std::mem::take(&mut plain)));
                }
                spans.push(InlineSpan::Url(url.to_owned()));
                i += url.len();
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        plain.push(ch);
        i += ch.len_utf8();
    }
    if !plain.is_empty() {
        spans.push(InlineSpan::Plain(plain));
    }
    spans
}

fn read_dropped_file(path: &std::path::Path) -> Result<DemoAttachment, &'static str> {
    if !path.is_absolute() {
        return Err("Drop a local file with an absolute path.");
    }
    let meta = path
        .symlink_metadata()
        .map_err(|_| "Couldn't inspect dropped file.")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_DROP_BYTES {
        return Err("Choose a nonempty regular file up to 20 MiB.");
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    opts.custom_flags(O_NOFOLLOW_ANY);
    let mut file = opts
        .open(path)
        .map_err(|_| "Couldn't open dropped file safely.")?;
    let mut buf = vec![0u8; MAX_PREVIEW_BYTES.min(meta.len() as usize)];
    let n = file
        .read(&mut buf)
        .map_err(|_| "Couldn't read dropped file.")?;
    buf.truncate(n);
    let text_preview = std::str::from_utf8(&buf)
        .ok()
        .filter(|s| !s.contains('\0'))
        .map(|s| truncate_utf8_bytes(s, MAX_PREVIEW_BYTES));
    let file_name = path
        .file_name()
        .map(|n| {
            n.to_string_lossy()
                .chars()
                .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "file".to_owned());
    let mime_type = if text_preview.is_some() {
        "text/plain".to_owned()
    } else {
        "application/octet-stream".to_owned()
    };
    Ok(DemoAttachment {
        file_name,
        mime_type,
        size: meta.len() as usize,
        dimensions: None,
        text_preview,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Folder {
    #[default]
    All,
    Unread,
    Pinned,
    Drafts,
    Archived,
}

impl Folder {
    fn heading(self) -> &'static str {
        match self {
            Self::All => "Chats",
            Self::Unread => "Unread",
            Self::Pinned => "Pinned",
            Self::Drafts => "Drafts",
            Self::Archived => "Archived",
        }
    }
}

fn sidebar_list_width(s: &State, window_width: f32) -> f32 {
    s.sidebar_width.width().min(window_width * 0.42)
}

fn sidebar_total_width(s: &State, window_width: f32) -> f32 {
    56.0 + 1.0 + sidebar_list_width(s, window_width)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
}

fn monogram(title: &str) -> String {
    let mut initials = String::new();
    for word in title.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            for upper in ch.to_uppercase() {
                initials.push(upper);
            }
            if initials.chars().count() >= 2 {
                break;
            }
        }
    }
    if initials.is_empty() {
        "#".to_owned()
    } else {
        initials.chars().take(2).collect()
    }
}

struct State {
    empty: bool,
    selected: Option<usize>,
    last_chat: usize,
    page: usize,
    appearance: Appearance,
    appearance_open: bool,
    text_size: TextScale,
    density: Density,
    sidebar_width: SidebarWidth,
    send_shortcut: SendShortcut,
    persist_settings: bool,
    settings_open: bool,
    settings_status: Option<&'static str>,
    diagnostics_open: bool,
    diagnostics_status: Option<&'static str>,
    diagnostics_paused: bool,
    diagnostics_stop: Option<Arc<AtomicBool>>,
    app_handle: Option<rune::AppHandle<State>>,
    diagnostics: Diagnostics,
    list_anchor: Option<ScrollAnchor>,
    search: TextEdit,
    pinned: BTreeSet<usize>,
    muted: BTreeSet<usize>,
    archived: BTreeSet<usize>,
    custom_chats: Vec<usize>,
    custom_titles: HashMap<usize, String>,
    new_chat_open: bool,
    new_chat_name: TextEdit,
    sidebar_status: Option<&'static str>,
    folder: Folder,
    sort_order: SortOrder,
    find_open: bool,
    find_query: TextEdit,
    find_index: usize,
    selected_message: Option<usize>,
    editing_message: Option<usize>,
    confirm_delete: Option<usize>,
    confirm_link: Option<String>,
    link_return_key: Option<String>,
    info_open: bool,
    edited_overrides: HashMap<(usize, usize), String>,
    deleted_messages: BTreeSet<(usize, usize)>,
    drop_error: Option<&'static str>,
    reply_to: Option<ReplyQuote>,
    pending_attachment: Option<DemoAttachment>,
    viewer: Option<DemoAttachment>,
    viewer_return_key: Option<String>,
    viewer_copied: bool,
    read_chats: BTreeSet<usize>,
    composer_error: Option<&'static str>,
    copied_index: Option<usize>,
    last_narrow: Cell<bool>,
    draft: TextEdit,
    sent: HashMap<usize, Vec<SentMessage>>,
    drafts: HashMap<usize, TextEdit>,
    active_demo_topic: Option<usize>,
    demo_viewing_all: bool,
    demo_topic_drafts: HashMap<usize, TextEdit>,
    forwarding: Option<(usize, String)>,
}

impl Default for State {
    fn default() -> Self {
        let mut read_chats = BTreeSet::new();
        read_chats.insert(0);
        Self {
            empty: false,
            selected: Some(0),
            last_chat: 0,
            page: 0,
            appearance: Appearance::System,
            appearance_open: false,
            text_size: TextScale::Default,
            density: Density::Comfortable,
            sidebar_width: SidebarWidth::Standard,
            send_shortcut: SendShortcut::ReturnSends,
            persist_settings: false,
            settings_open: false,
            settings_status: None,
            diagnostics_open: false,
            diagnostics_status: None,
            diagnostics_paused: false,
            diagnostics_stop: None,
            app_handle: None,
            diagnostics: Diagnostics::new(),
            list_anchor: None,
            search: TextEdit::default(),
            pinned: BTreeSet::new(),
            muted: BTreeSet::new(),
            archived: BTreeSet::new(),
            custom_chats: Vec::new(),
            custom_titles: HashMap::new(),
            new_chat_open: false,
            new_chat_name: TextEdit::default(),
            sidebar_status: None,
            folder: Folder::All,
            sort_order: SortOrder::Recent,
            find_open: false,
            find_query: TextEdit::default(),
            find_index: 0,
            selected_message: None,
            editing_message: None,
            confirm_delete: None,
            confirm_link: None,
            link_return_key: None,
            info_open: false,
            edited_overrides: HashMap::new(),
            deleted_messages: BTreeSet::new(),
            drop_error: None,
            reply_to: None,
            pending_attachment: None,
            viewer: None,
            viewer_return_key: None,
            viewer_copied: false,
            read_chats,
            composer_error: None,
            copied_index: None,
            last_narrow: Cell::new(false),
            draft: TextEdit::default(),
            sent: HashMap::new(),
            drafts: HashMap::new(),
            active_demo_topic: None,
            demo_viewing_all: false,
            demo_topic_drafts: HashMap::new(),
            forwarding: None,
        }
    }
}

const DEMO_COMMUNITY_CHAT: usize = 3;
const DEMO_CHANNEL_CHAT: usize = 4;

struct DemoTopic {
    id: usize,
    name: &'static str,
    preview: &'static str,
    unread: u32,
    is_general: bool,
    closed: bool,
}

const DEMO_TOPICS: [DemoTopic; 3] = [
    DemoTopic {
        id: 1,
        name: "General",
        preview: "Welcome to TeleRush Community.",
        unread: 2,
        is_general: true,
        closed: false,
    },
    DemoTopic {
        id: 2,
        name: "Design",
        preview: "Typography and contrast notes.",
        unread: 1,
        is_general: false,
        closed: false,
    },
    DemoTopic {
        id: 3,
        name: "Announcements",
        preview: "Community rules (read-only).",
        unread: 0,
        is_general: false,
        closed: true,
    },
];

fn demo_topic_key(topic_id: usize) -> String {
    format!("demo-topic-{topic_id}")
}

fn demo_chat_kind_label(chat: usize) -> Option<&'static str> {
    match chat {
        DEMO_COMMUNITY_CHAT => Some("Community"),
        DEMO_CHANNEL_CHAT => Some("Channel"),
        _ => None,
    }
}

fn demo_is_community(chat: usize) -> bool {
    chat == DEMO_COMMUNITY_CHAT
}

fn demo_is_channel(chat: usize) -> bool {
    chat == DEMO_CHANNEL_CHAT
}

fn chat_key(chat: usize) -> String {
    format!("chat-{chat}")
}

fn timeline_key(chat: usize) -> String {
    format!("history-{chat}")
}

fn field_key(chat: usize) -> String {
    format!("draft-{chat}")
}

fn is_outgoing(index: usize) -> bool {
    index >= HISTORY || index % 3 == 1
}

fn chat_title_for(s: &State, chat: usize) -> String {
    if chat == DEMO_COMMUNITY_CHAT {
        "TeleRush Community".to_owned()
    } else if chat == DEMO_CHANNEL_CHAT {
        "TeleRush Updates".to_owned()
    } else if chat >= CHAT_COUNT {
        s.custom_titles
            .get(&chat)
            .cloned()
            .unwrap_or_else(|| format!("Chat {chat}"))
    } else {
        chat_title(chat)
    }
}

fn chat_preview(s: &State, chat: usize) -> String {
    if let Some(last) = s.sent.get(&chat).and_then(|v| v.last()) {
        format!("You: {}", last.text)
    } else if chat >= CHAT_COUNT {
        "No messages yet.".to_owned()
    } else {
        message(chat, HISTORY - 1)
    }
}

fn draft_snippet(s: &State, chat: usize) -> Option<String> {
    let raw = if s.selected == Some(chat) {
        s.draft.text.as_str()
    } else {
        s.drafts.get(&chat).map_or("", |d| d.text.as_str())
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(make_snippet(trimmed))
    }
}

fn has_draft(s: &State, chat: usize) -> bool {
    draft_snippet(s, chat).is_some()
}

fn total_unread_count(s: &State) -> usize {
    // O(1) inclusion-exclusion for c in 1..CHAT_COUNT where c % 4 == 1 || c % 7 == 3.
    let n = CHAT_COUNT.saturating_sub(1);
    let div4 = if n >= 1 { (n - 1) / 4 + 1 } else { 0 };
    let div7 = if n >= 3 { (n - 3) / 7 + 1 } else { 0 };
    let both = if n >= 17 { (n - 17) / 28 + 1 } else { 0 };
    let mut total = div4 + div7 - both;
    let mut seen = BTreeSet::new();
    for &c in s.read_chats.iter().chain(s.archived.iter()) {
        if c < CHAT_COUNT && demo_initial_unread(c) > 0 && seen.insert(c) {
            total = total.saturating_sub(1);
        }
    }
    total
}

enum FilteredChats {
    All,
    Subset(Vec<usize>),
}

impl FilteredChats {
    fn from_state(s: &State) -> Self {
        let query = s.search.text.trim().to_lowercase();
        if s.folder == Folder::All
            && s.sort_order == SortOrder::Recent
            && s.pinned.is_empty()
            && s.archived.is_empty()
            && s.custom_chats.is_empty()
            && query.is_empty()
        {
            return Self::All;
        }
        let matches_folder = |chat: usize| match s.folder {
            Folder::All => !s.archived.contains(&chat),
            Folder::Unread => !s.archived.contains(&chat) && s.message_count_unread(chat) > 0,
            Folder::Pinned => s.pinned.contains(&chat),
            Folder::Drafts => has_draft(s, chat),
            Folder::Archived => s.archived.contains(&chat),
        };
        let matches_query = |chat: usize| {
            query.is_empty()
                || chat_title_for(s, chat).to_lowercase().contains(&query)
                || chat_preview(s, chat).to_lowercase().contains(&query)
        };
        let mut out = Vec::new();
        for &chat in s.custom_chats.iter().rev() {
            if matches_folder(chat) && matches_query(chat) {
                out.push(chat);
            }
        }
        for chat in 0..CHAT_COUNT {
            if matches_folder(chat) && matches_query(chat) {
                out.push(chat);
            }
        }
        // Sort while always keeping pinned chats on top.
        out.sort_by(|&a, &b| {
            let pa = !s.pinned.contains(&a);
            let pb = !s.pinned.contains(&b);
            pa.cmp(&pb).then_with(|| match s.sort_order {
                SortOrder::Recent => std::cmp::Ordering::Equal,
                SortOrder::UnreadFirst => s.message_count_unread(b).cmp(&s.message_count_unread(a)),
                SortOrder::NameAsc => chat_title_for(s, a)
                    .to_lowercase()
                    .cmp(&chat_title_for(s, b).to_lowercase()),
            })
        });
        Self::Subset(out)
    }

    fn len(&self) -> usize {
        match self {
            Self::All => CHAT_COUNT,
            Self::Subset(v) => v.len(),
        }
    }

    fn get(&self, index: usize) -> Option<usize> {
        match self {
            Self::All => (index < CHAT_COUNT).then_some(index),
            Self::Subset(v) => v.get(index).copied(),
        }
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn list_version(s: &State, filtered: &FilteredChats) -> usize {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    s.search.text.trim().to_lowercase().hash(&mut hasher);
    s.folder.hash(&mut hasher);
    s.sort_order.hash(&mut hasher);
    s.density.name().hash(&mut hasher);
    s.pinned.len().hash(&mut hasher);
    for &p in &s.pinned {
        p.hash(&mut hasher);
    }
    s.muted.len().hash(&mut hasher);
    s.archived.len().hash(&mut hasher);
    s.custom_chats.len().hash(&mut hasher);
    s.read_chats.len().hash(&mut hasher);
    filtered.len().hash(&mut hasher);
    if let FilteredChats::Subset(v) = filtered {
        v.hash(&mut hasher);
    }
    hasher.finish() as usize
}

fn message_body_and_quote(s: &State, chat: usize, index: usize) -> (String, Option<&ReplyQuote>) {
    if let Some(edited) = s.edited_overrides.get(&(chat, index)) {
        let quote = if index >= HISTORY {
            s.sent
                .get(&chat)
                .and_then(|v| v.get(index - HISTORY))
                .and_then(|m| m.reply_to.as_ref())
        } else {
            None
        };
        return (edited.clone(), quote);
    }
    if index < HISTORY {
        let body = if index == HISTORY - 1 {
            format!(
                "Check the docs at https://example.invalid/docs and run `cargo test --offline` ({chat}:{index})"
            )
        } else if index == HISTORY - 2 {
            format!("Sample snippet:\n```\nlet mode = \"demo\";\n```\n({chat}:{index})")
        } else {
            message(chat, index)
        };
        (body, None)
    } else {
        let m = &s.sent[&chat][index - HISTORY];
        (m.text.clone(), m.reply_to.as_ref())
    }
}

fn find_matches(s: &State, chat: usize, start: usize, end: usize) -> Vec<usize> {
    let query = s.find_query.text.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    (start..end)
        .filter(|&index| {
            let (body, quote) = message_body_and_quote(s, chat, index);
            body.to_lowercase().contains(&query)
                || quote.is_some_and(|q| q.snippet.to_lowercase().contains(&query))
        })
        .collect()
}

impl State {
    fn total(&self, chat: usize) -> usize {
        let base = if chat >= CHAT_COUNT { 0 } else { HISTORY };
        base + self.sent.get(&chat).map_or(0, Vec::len)
    }

    fn message_count_unread(&self, chat: usize) -> usize {
        if self.read_chats.contains(&chat) {
            0
        } else {
            demo_initial_unread(chat)
        }
    }

    fn save_settings(&self) {
        if self.persist_settings {
            AppConfig {
                appearance: self.appearance,
                text_scale: self.text_size,
                density: self.density,
                send_shortcut: self.send_shortcut,
                sidebar_width: self.sidebar_width,
            }
            .save();
        }
    }

    fn apply_config(&mut self, cfg: AppConfig) {
        self.appearance = cfg.appearance;
        self.text_size = cfg.text_scale;
        self.density = cfg.density;
        self.send_shortcut = cfg.send_shortcut;
        self.sidebar_width = cfg.sidebar_width;
    }

    fn select_chat(&mut self, next: Option<usize>, tx: &mut Tx) {
        if next.is_some() {
            tx.read_anchors("chats", 1, |s: &mut State, anchors, _| {
                s.list_anchor = anchors.into_iter().next();
            });
        }
        if let Some(old) = self.selected {
            let draft = std::mem::take(&mut self.draft);
            if old == DEMO_COMMUNITY_CHAT
                && let Some(tid) = self.active_demo_topic
            {
                if !draft.text.is_empty() {
                    self.demo_topic_drafts.insert(tid, draft);
                } else {
                    self.demo_topic_drafts.remove(&tid);
                }
            } else if !draft.text.is_empty() {
                self.drafts.insert(old, draft);
            }
        }
        self.active_demo_topic = None;
        self.demo_viewing_all = false;
        self.forwarding = None;
        self.appearance_open = false;
        self.settings_open = false;
        self.settings_status = None;
        self.stop_diagnostics_poller();
        self.diagnostics_open = false;
        self.diagnostics_status = None;
        self.find_open = false;
        self.find_query = TextEdit::default();
        self.find_index = 0;
        self.selected_message = None;
        self.editing_message = None;
        self.confirm_delete = None;
        self.confirm_link = None;
        self.link_return_key = None;
        self.info_open = false;
        self.drop_error = None;
        self.reply_to = None;
        self.pending_attachment = None;
        self.viewer = None;
        self.viewer_return_key = None;
        self.viewer_copied = false;
        self.composer_error = None;
        self.copied_index = None;
        self.selected = next;
        if let Some(chat) = next {
            self.read_chats.insert(chat);
            self.last_chat = chat;
            self.page = 0;
            self.draft = self.drafts.remove(&chat).unwrap_or_default();
            tx.focus_when_shown(field_key(chat), true);
            tx.scroll_to_bottom_instant(timeline_key(chat));
        } else {
            if let Some(anchor) = self.list_anchor.take() {
                tx.scroll_to_anchor(anchor);
            }
            tx.scroll_into_view(chat_key(self.last_chat));
            tx.focus_when_shown(chat_key(self.last_chat), true);
        }
    }

    fn open_demo_topic(&mut self, tid: usize, tx: &mut Tx) {
        if let Some(prev) = self.active_demo_topic {
            let draft = std::mem::take(&mut self.draft);
            if !draft.text.is_empty() {
                self.demo_topic_drafts.insert(prev, draft);
            } else {
                self.demo_topic_drafts.remove(&prev);
            }
        } else {
            let draft = std::mem::take(&mut self.draft);
            if !draft.text.is_empty() {
                self.drafts.insert(DEMO_COMMUNITY_CHAT, draft);
            }
        }
        self.active_demo_topic = Some(tid);
        self.demo_viewing_all = false;
        self.draft = self.demo_topic_drafts.remove(&tid).unwrap_or_default();
        self.composer_error = None;
        tx.focus_when_shown(field_key(DEMO_COMMUNITY_CHAT), true);
    }

    fn close_demo_topic(&mut self, tx: &mut Tx) {
        let prev = self.active_demo_topic;
        if let Some(tid) = prev {
            let draft = std::mem::take(&mut self.draft);
            if !draft.text.is_empty() {
                self.demo_topic_drafts.insert(tid, draft);
            } else {
                self.demo_topic_drafts.remove(&tid);
            }
        }
        self.active_demo_topic = None;
        self.demo_viewing_all = false;
        self.forwarding = None;
        self.draft = self.drafts.remove(&DEMO_COMMUNITY_CHAT).unwrap_or_default();
        self.composer_error = None;
        if let Some(tid) = prev {
            tx.focus_when_shown(demo_topic_key(tid), true);
        }
    }

    fn open_chat_context_menu(&mut self, chat: usize, anchor: rune::PointerPress, tx: &mut Tx) {
        let is_community = demo_is_community(chat);
        let is_pinned = self.pinned.contains(&chat);
        let is_muted = self.muted.contains(&chat);
        let is_unread = self.message_count_unread(chat) > 0;
        let is_archived = self.archived.contains(&chat);
        let has_any_draft = has_draft(self, chat)
            || (chat == DEMO_COMMUNITY_CHAT && !self.demo_topic_drafts.is_empty());
        let mut menu = PopupMenu::new()
            .item(PopupItem::new(
                "open",
                if is_community {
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
                "read",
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
        if has_any_draft {
            menu = menu.item(PopupItem::new("clear-draft", "Clear draft"));
        }
        menu = menu.item(PopupItem::new("copy-title", "Copy name"));
        tx.popup_menu(menu, anchor, move |s: &mut State, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            match action {
                "open" => s.select_chat(Some(chat), tx),
                "pin" => {
                    if !s.pinned.remove(&chat) {
                        s.pinned.insert(chat);
                        tx.scroll_into_view(chat_key(chat));
                    }
                }
                "mute" => {
                    if !s.muted.remove(&chat) {
                        s.muted.insert(chat);
                    }
                }
                "read" => {
                    if !s.read_chats.remove(&chat) {
                        s.read_chats.insert(chat);
                    }
                }
                "archive" => {
                    if !s.archived.remove(&chat) {
                        s.archived.insert(chat);
                    }
                }
                "info" => {
                    if s.selected != Some(chat) {
                        s.select_chat(Some(chat), tx);
                    }
                    s.info_open = true;
                }
                "clear-draft" => {
                    if s.selected == Some(chat) {
                        s.draft = TextEdit::default();
                    }
                    s.drafts.remove(&chat);
                    if chat == DEMO_COMMUNITY_CHAT {
                        s.demo_topic_drafts.clear();
                    }
                }
                "copy-title" => tx.copy(chat_title_for(s, chat)),
                _ => {}
            }
        });
    }

    fn open_message_context_menu(
        &mut self,
        chat: usize,
        index: usize,
        anchor: rune::PointerPress,
        tx: &mut Tx,
    ) {
        let mine = is_outgoing(index);
        let (body, _) = message_body_and_quote(self, chat, index);
        let attachment = if index < HISTORY {
            fixture_attachment(chat, index)
        } else {
            self.sent
                .get(&chat)
                .and_then(|v| v.get(index - HISTORY))
                .and_then(|m| m.attachment.clone())
        };
        let sender = if mine {
            "You".to_owned()
        } else {
            chat_title_for(self, chat)
        };
        let snippet = make_snippet(&body);
        let writable = !demo_is_channel(chat)
            && !(demo_is_community(chat)
                && self
                    .active_demo_topic
                    .is_some_and(|tid| DEMO_TOPICS.iter().any(|t| t.id == tid && t.closed)));
        let mut menu = PopupMenu::new();
        if writable {
            menu = menu.item(PopupItem::new("reply", "Reply"));
        }
        if !body.is_empty() {
            menu = menu.item(PopupItem::new("copy", "Copy text"));
        }
        menu = menu.item(PopupItem::new("forward", "Forward…"));
        if let Some(att) = &attachment {
            let _ = att;
            menu = menu.item(PopupItem::new("view", "View attachment"));
        }
        if mine && writable {
            menu = menu
                .separator()
                .item(PopupItem::new("edit", "Edit"))
                .item(PopupItem::new("delete", "Delete"));
        }
        if menu.entries.is_empty() {
            return;
        }
        let body_clone = body.clone();
        tx.popup_menu(menu, anchor, move |s: &mut State, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            match action {
                "reply" => {
                    s.reply_to = Some(ReplyQuote {
                        sender: sender.clone(),
                        snippet: snippet.clone(),
                    });
                    s.selected_message = None;
                    tx.focus(field_key(chat), true);
                }
                "copy" => {
                    tx.copy(body_clone.clone());
                    s.copied_index = Some(index);
                }
                "forward" => {
                    s.forwarding = Some((chat, body_clone.clone()));
                    s.selected_message = None;
                }
                "edit" => s.start_edit(index, body_clone.clone(), tx),
                "delete" => {
                    s.selected_message = Some(index);
                    s.confirm_delete = Some(index);
                }
                "view" => {
                    if let Some(att) = attachment.clone() {
                        s.open_viewer(att, format!("view-attachment-{index}"), tx);
                    }
                }
                _ => {}
            }
        });
    }

    fn send(&mut self, tx: &mut Tx) {
        let Some(chat) = self.selected else {
            return;
        };
        if demo_is_channel(chat) {
            return;
        }
        if demo_is_community(chat)
            && self
                .active_demo_topic
                .is_some_and(|tid| DEMO_TOPICS.iter().any(|t| t.id == tid && t.closed))
        {
            return;
        }
        if self.draft.is_composing()
            || (self.draft.text.trim().is_empty() && self.pending_attachment.is_none())
        {
            return;
        }
        if self.draft.text.chars().count() > MAX_MESSAGE_CHARS {
            self.composer_error = Some(TOO_LONG_ERROR);
            return;
        }
        self.composer_error = None;
        if let Some(edit_idx) = self.editing_message.take() {
            let text = std::mem::take(&mut self.draft).text.clone();
            if edit_idx >= HISTORY
                && let Some(msg) = self
                    .sent
                    .get_mut(&chat)
                    .and_then(|v| v.get_mut(edit_idx - HISTORY))
            {
                msg.text = text.clone();
            }
            self.edited_overrides.insert((chat, edit_idx), text);
            tx.focus(field_key(chat), true);
            return;
        }
        let text = std::mem::take(&mut self.draft).text.clone();
        let reply_to = self.reply_to.take();
        let attachment = self.pending_attachment.take();
        self.sent.entry(chat).or_default().push(SentMessage {
            text,
            reply_to,
            attachment,
        });
        self.page = 0;
        tx.focus(field_key(chat), true);
        tx.scroll_to_bottom_instant(timeline_key(chat));
    }

    fn start_edit(&mut self, index: usize, body: String, tx: &mut Tx) {
        self.editing_message = Some(index);
        self.reply_to = None;
        self.selected_message = None;
        self.confirm_delete = None;
        self.draft = TextEdit::default();
        self.draft.text = body;
        if let Some(chat) = self.selected {
            tx.focus(field_key(chat), true);
        }
    }

    fn cancel_edit(&mut self, tx: &mut Tx) {
        self.editing_message = None;
        self.draft = TextEdit::default();
        if let Some(chat) = self.selected {
            tx.focus(field_key(chat), true);
        }
    }

    fn confirm_delete_message(&mut self, index: usize) {
        if let Some(chat) = self.selected {
            self.deleted_messages.insert((chat, index));
        }
        self.confirm_delete = None;
        self.selected_message = None;
    }

    fn open_link_confirm(&mut self, url: String, return_key: String, tx: &mut Tx) {
        self.confirm_link = Some(url);
        self.link_return_key = Some(return_key);
        tx.focus_when_shown("Cancel link", true);
    }

    fn cancel_link_confirm(&mut self, tx: &mut Tx) {
        self.confirm_link = None;
        if let Some(key) = self.link_return_key.take() {
            tx.focus_when_shown(key, true);
        }
    }

    fn confirm_open_link(&mut self, tx: &mut Tx) {
        let Some(url) = self.confirm_link.take() else {
            return;
        };
        #[cfg(not(test))]
        if url.starts_with("https://") || url.starts_with("http://") {
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("/usr/bin/open")
                .arg(&url)
                .spawn();
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", &url])
                .spawn();
        }
        let _ = url;
        if let Some(key) = self.link_return_key.take() {
            tx.focus_when_shown(key, true);
        }
    }

    fn open_info(&mut self, tx: &mut Tx) {
        self.info_open = true;
        tx.focus_when_shown("Close info", true);
    }

    fn close_info(&mut self, tx: &mut Tx) {
        self.info_open = false;
        tx.focus_when_shown("Info", true);
    }

    fn on_drop_files(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        let Some(first) = paths.first() else {
            return;
        };
        match read_dropped_file(first) {
            Ok(att) => {
                self.pending_attachment = Some(att);
                self.drop_error = None;
                if let Some(chat) = self.selected {
                    tx.focus(field_key(chat), true);
                }
            }
            Err(err) => {
                self.drop_error = Some(err);
            }
        }
    }

    fn attach_sample(&mut self) {
        let content = "Sample local note attached in demo mode.\nNo files leave this Mac.\n";
        self.pending_attachment = Some(DemoAttachment {
            file_name: "sample-note.txt".to_owned(),
            mime_type: "text/plain".to_owned(),
            size: content.len(),
            dimensions: None,
            text_preview: Some(truncate_utf8_bytes(content, MAX_PREVIEW_BYTES)),
        });
    }

    fn open_viewer(&mut self, attachment: DemoAttachment, return_key: String, tx: &mut Tx) {
        self.viewer = Some(attachment);
        self.viewer_return_key = Some(return_key);
        self.viewer_copied = false;
        tx.focus_when_shown("Close viewer", true);
    }

    fn close_viewer(&mut self, tx: &mut Tx) {
        self.viewer = None;
        self.viewer_copied = false;
        if let Some(key) = self.viewer_return_key.take() {
            tx.focus_when_shown(key, true);
        }
    }

    fn toggle_pin(&mut self, chat: usize) {
        if !self.pinned.remove(&chat) {
            self.pinned.insert(chat);
        }
    }

    fn toggle_mute(&mut self, chat: usize) {
        if !self.muted.remove(&chat) {
            self.muted.insert(chat);
        }
    }

    fn toggle_archive(&mut self, chat: usize) {
        if !self.archived.remove(&chat) {
            self.archived.insert(chat);
        }
    }

    fn mark_all_read(&mut self) {
        for c in 0..CHAT_COUNT {
            self.read_chats.insert(c);
        }
        self.sidebar_status = Some("All chats marked as read.");
    }

    fn reset_filters(&mut self) {
        self.search = TextEdit::default();
        self.folder = Folder::All;
        self.sidebar_status = None;
    }

    fn create_local_chat(&mut self, tx: &mut Tx) {
        let title = self.new_chat_name.text.trim().to_owned();
        if title.is_empty() {
            return;
        }
        let id = CHAT_COUNT + self.custom_chats.len();
        self.custom_chats.push(id);
        self.custom_titles.insert(id, title);
        self.new_chat_name = TextEdit::default();
        self.new_chat_open = false;
        self.folder = Folder::All;
        self.search = TextEdit::default();
        self.select_chat(Some(id), tx);
    }

    fn cancel_new_chat(&mut self, tx: &mut Tx) {
        self.new_chat_open = false;
        self.new_chat_name = TextEdit::default();
        tx.focus_when_shown("New chat", true);
    }

    fn close_find(&mut self, tx: &mut Tx) {
        self.find_open = false;
        self.find_query = TextEdit::default();
        self.find_index = 0;
        tx.focus("Find", true);
    }

    fn reset_find(&mut self) {
        self.find_open = false;
        self.find_query = TextEdit::default();
        self.find_index = 0;
        self.selected_message = None;
    }

    fn open_settings(&mut self, tx: &mut Tx) {
        self.appearance_open = false;
        self.stop_diagnostics_poller();
        self.diagnostics_open = false;
        self.settings_open = true;
        self.settings_status = None;
        tx.focus_when_shown("Done", true);
    }

    fn stop_diagnostics_poller(&mut self) {
        if let Some(stop) = self.diagnostics_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    #[cfg(test)]
    fn start_diagnostics_poller(&mut self) {
        self.stop_diagnostics_poller();
    }

    #[cfg(not(test))]
    fn start_diagnostics_poller(&mut self) {
        self.stop_diagnostics_poller();
        if !self.diagnostics_open || self.diagnostics_paused {
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        let pid = self.diagnostics.pid();
        let need_ram = self.diagnostics.sys().total_ram_bytes.is_none();
        let mut last_footprint = self.diagnostics.latest().and_then(|s| s.footprint_bytes);
        let stop = Arc::new(AtomicBool::new(false));
        self.diagnostics_stop = Some(Arc::clone(&stop));
        std::thread::spawn(move || {
            let mut tick: u64 = 0;
            while !stop.load(Ordering::Relaxed) {
                let res = diagnostics::probe_staggered(
                    pid,
                    diagnostics::should_probe_footprint(tick),
                    diagnostics::should_probe_disk(tick),
                    tick == 0 && need_ram,
                    last_footprint,
                );
                if let Some(fp) = res.sample.as_ref().and_then(|s| s.footprint_bytes) {
                    last_footprint = Some(fp);
                }
                let stop_check = Arc::clone(&stop);
                handle.update(move |s, _| {
                    if !stop_check.load(Ordering::Relaxed)
                        && s.diagnostics_open
                        && !s.diagnostics_paused
                    {
                        s.diagnostics.apply_probe(res);
                    }
                });
                tick = tick.wrapping_add(1);
                for _ in 0..10 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
        });
    }

    fn toggle_diagnostics_live(&mut self) {
        self.diagnostics_paused = !self.diagnostics_paused;
        if self.diagnostics_paused {
            self.stop_diagnostics_poller();
            self.diagnostics_status = Some("Paused");
        } else {
            self.diagnostics_status = Some("Live (2s)");
            self.start_diagnostics_poller();
        }
    }

    fn open_diagnostics(&mut self, tx: &mut Tx) {
        self.appearance_open = false;
        self.settings_open = false;
        self.info_open = false;
        self.diagnostics_open = true;
        #[cfg(not(test))]
        if self.app_handle.is_none() {
            self.diagnostics.refresh();
        }
        self.diagnostics_status = Some(if self.diagnostics_paused {
            "Paused"
        } else {
            "Live (2s)"
        });
        self.start_diagnostics_poller();
        tx.focus_when_shown("Close diagnostics", true);
    }

    fn refresh_diagnostics(&mut self) {
        #[cfg(not(test))]
        if let Some(handle) = self.app_handle.clone() {
            let pid = self.diagnostics.pid();
            let need_ram = !self.diagnostics.sys_loaded();
            let last_fp = self.diagnostics.latest().and_then(|s| s.footprint_bytes);
            std::thread::spawn(move || {
                let res = diagnostics::probe_staggered(pid, true, true, need_ram, last_fp);
                handle.update(move |s, _| {
                    if s.diagnostics_open {
                        s.diagnostics.apply_probe(res);
                    }
                });
            });
        } else {
            self.diagnostics.refresh();
        }
        self.diagnostics_status = Some("Refreshed");
    }

    fn close_diagnostics(&mut self, tx: &mut Tx) {
        self.stop_diagnostics_poller();
        self.diagnostics_open = false;
        self.diagnostics_status = None;
        tx.focus_when_shown("Diagnostics", true);
    }

    fn close_settings(&mut self, tx: &mut Tx) {
        self.settings_open = false;
        self.settings_status = None;
        tx.focus_when_shown("Settings", true);
    }

    fn reset_settings(&mut self) {
        self.appearance = Appearance::System;
        self.text_size = TextScale::Default;
        self.density = Density::Comfortable;
        self.sidebar_width = SidebarWidth::Standard;
        self.send_shortcut = SendShortcut::ReturnSends;
        self.settings_status = Some("Settings reset to defaults.");
        self.save_settings();
    }

    fn step_find(&mut self, forward: bool, tx: &mut Tx) {
        let Some(chat) = self.selected else {
            return;
        };
        let end = self.total(chat) - self.page * MAX_WINDOW;
        let start = end.saturating_sub(MAX_WINDOW);
        let matches = find_matches(self, chat, start, end);
        if matches.is_empty() {
            self.find_index = 0;
            return;
        }
        let len = matches.len();
        self.find_index = if forward {
            (self.find_index + 1) % len
        } else {
            (self.find_index + len - 1) % len
        };
        tx.scroll_into_view(format!("message-{}", matches[self.find_index]));
    }

    fn cancel_reply(&mut self, tx: &mut Tx) {
        self.reply_to = None;
        if let Some(chat) = self.selected {
            tx.focus(field_key(chat), true);
        }
    }

    fn on_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.empty {
            return false;
        }
        // Alt+Down / Alt+Up switches to next/previous chat in filtered list.
        if key.mods.alt && !key.mods.cmd && !key.mods.ctrl {
            let delta = match key.key {
                Key::Down => 1isize,
                Key::Up => -1isize,
                _ => return false,
            };
            let list = FilteredChats::from_state(self);
            if list.is_empty() {
                return false;
            }
            let current_pos = self.selected.and_then(|sel| match &list {
                FilteredChats::All => (sel < CHAT_COUNT).then_some(sel),
                FilteredChats::Subset(v) => v.iter().position(|&c| c == sel),
            });
            let next_pos = match current_pos {
                Some(p) if delta > 0 => (p + 1).min(list.len() - 1),
                Some(p) => p.saturating_sub(1),
                None => 0,
            };
            if let Some(chat) = list.get(next_pos) {
                self.select_chat(Some(chat), tx);
                tx.scroll_into_view(chat_key(chat));
            }
            return true;
        }
        if !key.mods.cmd || key.mods.ctrl || key.mods.alt {
            return false;
        }
        match &key.key {
            Key::Text(t) if t == "1" => {
                self.folder = Folder::All;
                self.sidebar_status = None;
                true
            }
            Key::Text(t) if t == "2" => {
                self.folder = Folder::Unread;
                self.sidebar_status = None;
                true
            }
            Key::Text(t) if t == "3" => {
                self.folder = Folder::Pinned;
                self.sidebar_status = None;
                true
            }
            Key::Text(t) if t == "4" => {
                self.folder = Folder::Drafts;
                self.sidebar_status = None;
                true
            }
            Key::Text(t) if t == "5" => {
                self.folder = Folder::Archived;
                self.sidebar_status = None;
                true
            }
            Key::Text(t) if t.eq_ignore_ascii_case("k") => {
                if self.last_narrow.get() && self.selected.is_some() {
                    self.select_chat(None, tx);
                }
                tx.focus_when_shown("search-chats", true);
                true
            }
            Key::Text(t) if t.eq_ignore_ascii_case("f") && self.selected.is_some() => {
                self.settings_open = false;
                self.find_open = true;
                tx.focus_when_shown("find-in-chat", true);
                true
            }
            Key::Text(t) if t == "," => {
                self.open_settings(tx);
                true
            }
            Key::Text(t) if key.mods.shift && t.eq_ignore_ascii_case("d") => {
                if self.diagnostics_open {
                    self.close_diagnostics(tx);
                } else {
                    self.open_diagnostics(tx);
                }
                true
            }
            _ => false,
        }
    }

    fn close_appearance(&mut self, tx: &mut Tx) {
        self.appearance_open = false;
        tx.focus("Appearance", true);
    }

    fn set_appearance(&mut self, appearance: Appearance, tx: &mut Tx) {
        self.appearance = appearance;
        self.appearance_open = false;
        self.save_settings();
        tx.focus("Appearance", true);
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.stop_diagnostics_poller();
    }
}

// Kept for login.rs.
fn label(value: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(Color::srgb(color))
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
    fn for_dark(dark: bool, scale: f32) -> Self {
        let (paper, ink, muted, teal, side, selected, divider) = if dark {
            (
                0x151b1b, 0xf1f5f4, 0xb1bfbd, 0x71decb, 0x202827, 0x183d38, 0x2d3836,
            )
        } else {
            (
                0xffffff, 0x192322, 0x505d5c, 0x00695f, 0xf3f6f5, 0xd8efeb, 0xd6dfdd,
            )
        };
        Self {
            paper,
            ink,
            muted,
            teal,
            side,
            selected,
            divider,
            scale,
        }
    }

    fn msg_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale))
            .color(Color::srgb(color))
    }

    fn name_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(TextStyle::new(14.0 * self.scale, 600.0).lh(19.0 * self.scale))
            .color(Color::srgb(color))
    }

    fn meta_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(TextStyle::new(13.0 * self.scale, 400.0).lh(18.0 * self.scale))
            .color(Color::srgb(color))
    }

    fn small_meta_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(
                TextStyle::new(12.0 * self.scale, 400.0)
                    .lh(16.0 * self.scale)
                    .features("tnum"),
            )
            .color(Color::srgb(color))
    }

    fn mono_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(
                TextStyle::new(13.0 * self.scale, 400.0)
                    .lh(19.0 * self.scale)
                    .mono(),
            )
            .color(Color::srgb(color))
    }

    fn tabular_meta_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(
                TextStyle::new(13.0 * self.scale, 400.0)
                    .lh(18.0 * self.scale)
                    .features("tnum"),
            )
            .color(Color::srgb(color))
    }

    fn selection_fill(self) -> Color {
        Color::srgb(self.teal).alpha(0.28)
    }

    fn h_divider(self) -> El {
        row().w_full().h(1.0).fill(Color::srgb(self.divider))
    }

    fn v_divider(self) -> El {
        col().w(1.0).h_full().fill(Color::srgb(self.divider))
    }

    #[allow(clippy::too_many_arguments)]
    fn icon_button(
        self,
        key: &'static str,
        accessible_label: &'static str,
        kind: IconKind,
        enabled: bool,
        primary: bool,
        active: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let fg = if primary && enabled {
            self.paper
        } else if !enabled {
            self.muted
        } else if active {
            self.teal
        } else {
            self.ink
        };
        let fill = if primary && enabled {
            Color::srgb(self.teal)
        } else if active && enabled {
            Color::srgb(self.selected)
        } else {
            Color::TRANSPARENT
        };
        let icon_size = 18.0 * self.scale.min(1.3);
        let mut control = row()
            .key(key)
            .role("button")
            .label(accessible_label)
            .min_h(44.0)
            .min_w(44.0)
            .center()
            .radius(8.0)
            .fill(fill)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(kind, icon_size, Color::srgb(fg)));
        if !primary && !enabled {
            control = control.border(1.0, Color::srgb(self.divider));
        }
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control.disabled(true)
        }
    }

    fn button(
        self,
        name: &'static str,
        enabled: bool,
        primary: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let fg = if primary && enabled {
            self.paper
        } else if enabled {
            self.ink
        } else {
            self.muted
        };
        let fill = if primary && enabled {
            Color::srgb(self.teal)
        } else {
            Color::TRANSPARENT
        };
        let mut control = row()
            .key(name)
            .role("button")
            .label(name)
            .min_h(44.0)
            .min_w(44.0)
            .px(10.0)
            .center()
            .radius(8.0)
            .fill(fill)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(self.name_text(name, fg));
        if !primary && !enabled {
            control = control.border(1.0, Color::TRANSPARENT);
        }
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control.disabled(true)
        }
    }

    fn appearance_option(self, current: Appearance, choice: Appearance) -> El {
        let chosen = current == choice;
        let name = choice.name();
        let fg = if chosen { self.teal } else { self.ink };
        let mut option = row()
            .key(format!("appearance-{name}"))
            .role("button")
            .label(format!("Appearance: {name}"))
            .a11y_selected(chosen)
            .w_full()
            .min_h(44.0)
            .px(12.0)
            .center_y()
            .justify_between()
            .radius(8.0)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.06))
            .on_press(move |s: &mut State, tx: &mut Tx| s.set_appearance(choice, tx))
            .child(self.name_text(name, fg));
        if chosen {
            option = option.child(self.name_text("✓", self.teal).key("appearance-check"));
        }
        option
    }

    fn chat_row(self, s: &State, chat: usize, pos: usize) -> El {
        let chosen = s.last_chat == chat;
        let pinned = s.pinned.contains(&chat);
        let muted = s.muted.contains(&chat);
        let archived = s.archived.contains(&chat);
        let unread = s.message_count_unread(chat);
        let total = s.total(chat);
        let last_time = if total > 0 {
            msg_time(total - 1)
        } else {
            "Now".to_owned()
        };
        let draft = draft_snippet(s, chat);
        let preview = draft
            .as_ref()
            .map_or_else(|| chat_preview(s, chat), |d| format!("Draft: {d}"));
        let title = chat_title_for(s, chat);
        let accent_bar = col()
            .w(3.0)
            .h(if chosen { 36.0 } else { 0.0 })
            .radius(2.0)
            .fill(if chosen {
                Color::srgb(self.teal)
            } else {
                Color::TRANSPARENT
            });
        let (badge_sz, badge_rad) = if s.density == Density::Compact {
            (32.0, 9.0)
        } else {
            (36.0, 10.0)
        };
        let badge = row()
            .key("monogram")
            .size(badge_sz, badge_sz)
            .shrink()
            .radius(badge_rad)
            .center()
            .fill(Color::srgb(if chosen { self.teal } else { self.paper }))
            .border(
                if chosen { 0.0 } else { 1.0 },
                Color::srgb(if chosen { self.teal } else { self.divider }),
            )
            .child(self.name_text(monogram(&title), if chosen { self.paper } else { self.ink }));
        let accessible = format!(
            "{title}{}{}{}{}{}, {last_time}, {preview}",
            if pinned { ", pinned" } else { "" },
            if muted { ", muted" } else { "" },
            if archived { ", archived" } else { "" },
            if unread > 0 {
                format!(", {unread} unread")
            } else {
                String::new()
            },
            if chosen { ", selected" } else { "" }
        );
        // Line 1: Chat Title (grow, truncate) + Timestamp (right-aligned, tnum).
        let line1 = row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                self.name_text(&title, if chosen { self.teal } else { self.ink })
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(self.small_meta_text(last_time, self.muted).key("row-time"));
        // Line 2: Preview (grow, truncate) + compact icon/badge status cluster.
        let preview_color = if draft.is_some() {
            self.teal
        } else {
            self.muted
        };
        let mut status_cluster = row().gap(4.0).center_y();
        if pinned {
            status_cluster =
                status_cluster.child(row().key("pinned-indicator").child(icons::render(
                    IconKind::Pin,
                    13.0,
                    Color::srgb(self.muted),
                )));
        }
        if muted {
            status_cluster =
                status_cluster.child(row().key("muted-indicator").child(icons::render(
                    IconKind::Mute,
                    13.0,
                    Color::srgb(self.muted),
                )));
        }
        if archived {
            status_cluster = status_cluster.child(row().key("archived-indicator").child(
                icons::render(IconKind::Archive, 13.0, Color::srgb(self.muted)),
            ));
        }
        if unread > 0 {
            status_cluster = status_cluster.child(
                row()
                    .key("unread-badge")
                    .px(5.0)
                    .py(1.0)
                    .radius(10.0)
                    .fill(Color::srgb(self.teal))
                    .child(
                        text(unread.to_string())
                            .font(
                                TextStyle::new(11.0 * self.scale, 600.0)
                                    .lh(15.0 * self.scale)
                                    .features("tnum"),
                            )
                            .color(Color::srgb(self.paper)),
                    ),
            );
        }
        if chosen {
            status_cluster =
                status_cluster.child(self.small_meta_text("✓", self.teal).key("selected"));
        }
        let line2 = row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                self.meta_text(preview, preview_color)
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(status_cluster);
        row()
            .w_full()
            .h(s.density.row_height(self.scale))
            .pl(2.0)
            .pr(10.0)
            .py(if s.density == Density::Compact {
                4.0
            } else {
                6.0
            })
            .gap(8.0)
            .center_y()
            .role("button")
            .label(accessible)
            .a11y_selected(chosen)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.05))
            .on_key(move |s: &mut State, key, tx| {
                let list = FilteredChats::from_state(s);
                match key.key {
                    Key::Down => {
                        if let Some(next_chat) = list.get(pos + 1) {
                            tx.scroll_into_view(chat_key(next_chat));
                            tx.focus_when_shown(chat_key(next_chat), true);
                        }
                        true
                    }
                    Key::Up => {
                        if pos == 0 {
                            tx.focus("search-chats", true);
                        } else if let Some(prev_chat) = list.get(pos - 1) {
                            tx.scroll_into_view(chat_key(prev_chat));
                            tx.focus_when_shown(chat_key(prev_chat), true);
                        }
                        true
                    }
                    _ => false,
                }
            })
            .on_press(move |s: &mut State, tx: &mut Tx| s.select_chat(Some(chat), tx))
            .on_secondary_press(move |s: &mut State, p, tx: &mut Tx| {
                s.open_chat_context_menu(chat, p, tx);
            })
            .child(accent_bar)
            .child(badge)
            .child(col().grow(1.0).shrink().gap(2.0).child(line1).child(line2))
    }

    fn rail_folder_button(
        self,
        current: Folder,
        target: Folder,
        key: &'static str,
        label: &'static str,
        icon: IconKind,
        count: usize,
    ) -> El {
        let active = current == target;
        let fg = if active { self.teal } else { self.ink };
        let bar = col()
            .w(3.0)
            .h(if active { 22.0 } else { 0.0 })
            .radius(2.0)
            .fill(if active {
                Color::srgb(self.teal)
            } else {
                Color::TRANSPARENT
            });
        let accessible = if count > 0 {
            format!("{label} ({count})")
        } else {
            label.to_owned()
        };
        let mut inner = col()
            .key(key)
            .role("button")
            .label(accessible)
            .a11y_selected(active)
            .size(44.0, 44.0)
            .center()
            .radius(8.0)
            .fill(Color::srgb(if active { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.06))
            .on_press(move |s: &mut State| {
                s.folder = target;
                s.sidebar_status = None;
            })
            .child(icons::render(
                icon,
                18.0 * self.scale.min(1.2),
                Color::srgb(fg),
            ));
        if count > 0 {
            let badge_txt = if count > 99 {
                "99+".to_owned()
            } else {
                count.to_string()
            };
            inner = inner.child(
                text(badge_txt)
                    .font(TextStyle::new(10.0, 600.0).lh(12.0).features("tnum"))
                    .color(Color::srgb(if active { self.teal } else { self.muted })),
            );
        }
        row().w_full().center_y().gap(2.0).child(bar).child(inner)
    }

    fn sidebar(self, s: &State, narrow: bool, window_width: f32) -> El {
        let filtered = Rc::new(FilteredChats::from_state(s));
        let key_list = Rc::clone(&filtered);
        let row_list = Rc::clone(&filtered);
        let version = list_version(s, &filtered);
        let search_field = text_input(
            &s.search,
            TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
        )
        .key("search-chats")
        .label("Search chats")
        .placeholder("Search chats", Color::srgb(self.muted))
        .single_line()
        .color(Color::srgb(self.ink))
        .grow(1.0)
        .shrink()
        .px(8.0)
        .on_edit(|s: &mut State| &mut s.search)
        .on_key_preview(|s: &mut State, key, tx| match key.key {
            Key::Down => {
                if let Some(first) = FilteredChats::from_state(s).get(0) {
                    tx.scroll_into_view(chat_key(first));
                    tx.focus_when_shown(chat_key(first), true);
                }
                true
            }
            Key::Escape if !s.search.text.is_empty() => {
                s.search = TextEdit::default();
                tx.focus("search-chats", true);
                true
            }
            _ => false,
        })
        .on_submit(|s: &mut State, tx| {
            if s.search.is_composing() || s.search.text.trim().is_empty() {
                return;
            }
            if let Some(first) = FilteredChats::from_state(s).get(0) {
                s.select_chat(Some(first), tx);
            }
        });
        let mut search_box = row()
            .key("search-box")
            .w_full()
            .min_h(44.0)
            .pl(10.0)
            .center_y()
            .radius(8.0)
            .fill(Color::srgb(self.paper))
            .border(1.0, Color::srgb(self.divider))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(
                IconKind::Search,
                15.0 * self.scale.min(1.2),
                Color::srgb(self.muted),
            ))
            .child(search_field);
        if !s.search.text.is_empty() {
            search_box = search_box.child(self.icon_button(
                "Clear search",
                "Clear search",
                IconKind::Close,
                true,
                false,
                false,
                |s: &mut State, tx: &mut Tx| {
                    s.search = TextEdit::default();
                    tx.focus("search-chats", true);
                },
            ));
        }
        let unread_count = total_unread_count(s);
        let pinned_count = s.pinned.len();
        let drafts_count = {
            let mut n = 0;
            for &c in &s.custom_chats {
                if has_draft(s, c) {
                    n += 1;
                }
            }
            for c in s.drafts.keys() {
                if *c < CHAT_COUNT && s.selected != Some(*c) && !s.drafts[c].text.trim().is_empty()
                {
                    n += 1;
                }
            }
            if let Some(sel) = s.selected
                && sel < CHAT_COUNT
                && !s.draft.text.trim().is_empty()
            {
                n += 1;
            }
            n
        };
        let archived_count = s.archived.len();
        let rail_w = if narrow { 52.0 } else { 56.0 };
        let folder_rail = col()
            .key("folder-rail")
            .w(rail_w)
            .h_full()
            .py(6.0)
            .gap(4.0)
            .fill(Color::srgb(self.side))
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .gap(4.0)
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::All,
                        "Filter all",
                        "All chats",
                        IconKind::Chats,
                        0,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Unread,
                        "Filter unread",
                        "Unread chats",
                        IconKind::Unread,
                        unread_count,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Pinned,
                        "Filter pinned",
                        "Pinned chats",
                        IconKind::Pinned,
                        pinned_count,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Drafts,
                        "Filter drafts",
                        "Draft chats",
                        IconKind::Edit,
                        drafts_count,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Archived,
                        "Filter archived",
                        "Archived chats",
                        IconKind::Archive,
                        archived_count,
                    )),
            )
            .child(self.icon_button(
                "Diagnostics",
                "Resources and Diagnostics",
                IconKind::Activity,
                true,
                false,
                s.diagnostics_open,
                |s, tx| {
                    if s.diagnostics_open {
                        s.close_diagnostics(tx);
                    } else {
                        s.open_diagnostics(tx);
                    }
                },
            ))
            .child(self.icon_button(
                "Settings",
                "Settings",
                IconKind::Settings,
                true,
                false,
                s.settings_open,
                State::open_settings,
            ));
        let query_non_empty = !s.search.text.trim().is_empty();
        let empty_list_msg = if query_non_empty {
            "No matching chats."
        } else {
            match s.folder {
                Folder::All => "No chats to show.",
                Folder::Unread => "No unread chats.",
                Folder::Pinned => "No pinned chats.",
                Folder::Drafts => "No drafts.",
                Folder::Archived => "No archived chats.",
            }
        };
        let is_filtered = query_non_empty || s.folder != Folder::All;
        let total_chats = CHAT_COUNT + s.custom_chats.len();
        let shown = filtered.len();
        let summary_text = if is_filtered {
            format!("{shown}/{total_chats}")
        } else {
            format!("{total_chats}")
        };
        let header_actions = row()
            .gap(2.0)
            .center_y()
            .child(self.icon_button(
                "New chat",
                "New chat",
                IconKind::NewChat,
                true,
                false,
                s.new_chat_open,
                |s, tx| {
                    s.new_chat_open = !s.new_chat_open;
                    if s.new_chat_open {
                        tx.focus_when_shown("new-chat-name", true);
                    } else {
                        s.new_chat_name = TextEdit::default();
                    }
                },
            ))
            .child(self.icon_button(
                "Sort chats",
                match s.sort_order {
                    SortOrder::Recent => "Sort chats, Recent",
                    SortOrder::UnreadFirst => "Sort chats, Unread first",
                    SortOrder::NameAsc => "Sort chats, Name A-Z",
                },
                IconKind::Sort,
                true,
                false,
                s.sort_order != SortOrder::Recent,
                |s: &mut State, _| {
                    s.sort_order = s.sort_order.next();
                    s.sidebar_status = None;
                },
            ));
        let mut tool_actions = row().gap(2.0).center_y();
        if unread_count > 0 {
            tool_actions = tool_actions.child(self.icon_button(
                "Mark all read",
                "Mark all read",
                IconKind::MarkAllRead,
                true,
                false,
                false,
                |s: &mut State, _| s.mark_all_read(),
            ));
        }
        if is_filtered {
            tool_actions = tool_actions.child(self.icon_button(
                "Reset filters",
                "Reset filters",
                IconKind::Close,
                true,
                false,
                false,
                |s: &mut State, _| s.reset_filters(),
            ));
        }
        let sidebar_tools = row()
            .key("sidebar-tools")
            .w_full()
            .px(12.0)
            .pb(6.0)
            .gap(6.0)
            .center_y()
            .justify_between()
            .child(
                self.small_meta_text(summary_text, self.muted)
                    .key("summary-count")
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(tool_actions);
        let list_area = if filtered.is_empty() {
            col()
                .key("inbox")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(12.0)
                .child(
                    self.meta_text(empty_list_msg, self.muted)
                        .key("no-matching-chats")
                        .live_region(LiveRegion::Polite),
                )
        } else {
            let rows = col()
                .key("chats")
                .w_full()
                .virtual_rows(
                    filtered.len(),
                    s.density.row_height(self.scale),
                    move |_: &State, i| chat_key(key_list.get(i).unwrap_or(i)).into(),
                    move |s, i| {
                        let chat = row_list.get(i).unwrap_or(i);
                        self.chat_row(s, chat, i)
                    },
                )
                .virtual_rows_version(version);
            col()
                .key("inbox")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows)
        };
        let mut footer = col()
            .key("appearance-footer")
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(4.0)
            .child(
                row()
                    .key("Appearance")
                    .role("button")
                    .label(format!("Appearance, {}", s.appearance.name()))
                    .expanded(s.appearance_open)
                    .w_full()
                    .min_h(44.0)
                    .px(12.0)
                    .center_y()
                    .justify_between()
                    .radius(8.0)
                    .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(self.ink).alpha(0.06))
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.appearance_open = !s.appearance_open;
                        tx.focus("Appearance", true);
                    })
                    .child(self.name_text("Appearance", self.ink))
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(self.meta_text(s.appearance.name(), self.muted))
                            .child(
                                self.name_text(if s.appearance_open { "−" } else { "+" }, self.ink),
                            ),
                    ),
            );
        if s.appearance_open {
            footer = footer
                .on_escape(State::close_appearance)
                .child(self.appearance_option(s.appearance, Appearance::System))
                .child(self.appearance_option(s.appearance, Appearance::Light))
                .child(self.appearance_option(s.appearance, Appearance::Dark));
        }
        let mut pane = col()
            .key("chat-list-column")
            .h_full()
            .fill(Color::srgb(self.side))
            .child(
                row()
                    .key("sidebar-header")
                    .w_full()
                    .h(48.0)
                    .px(12.0)
                    .gap(6.0)
                    .center_y()
                    .justify_between()
                    .child(
                        text(s.folder.heading())
                            .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                            .color(Color::srgb(self.ink))
                            .key("list-heading")
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    )
                    .child(header_actions),
            );
        if s.new_chat_open {
            let new_field = text_input(
                &s.new_chat_name,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("new-chat-name")
            .label("New local chat")
            .placeholder("New local chat", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .grow(1.0)
            .shrink()
            .min_h(44.0)
            .px(10.0)
            .on_edit(|s: &mut State| &mut s.new_chat_name)
            .on_key_preview(|s: &mut State, key, tx| {
                if matches!(key.key, Key::Escape) {
                    s.cancel_new_chat(tx);
                    return true;
                }
                false
            })
            .on_submit(|s: &mut State, tx| {
                if !s.new_chat_name.is_composing() {
                    s.create_local_chat(tx);
                }
            });
            pane = pane.child(
                row()
                    .key("new-chat-row")
                    .w_full()
                    .px(12.0)
                    .pb(6.0)
                    .gap(6.0)
                    .center_y()
                    .child(
                        row()
                            .grow(1.0)
                            .shrink()
                            .min_h(44.0)
                            .radius(8.0)
                            .fill(Color::srgb(self.paper))
                            .border(1.0, Color::srgb(self.divider))
                            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                            .child(new_field),
                    )
                    .child(self.button(
                        "Create",
                        !s.new_chat_name.text.trim().is_empty(),
                        true,
                        State::create_local_chat,
                    )),
            );
        }
        let mut pane = pane
            .child(row().w_full().px(12.0).pb(6.0).child(search_box))
            .child(sidebar_tools);
        if let Some(status) = s.sidebar_status {
            pane = pane.child(
                self.small_meta_text(status, self.teal)
                    .key("sidebar-status")
                    .px(12.0)
                    .pb(4.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let list_col = pane
            .child(self.h_divider())
            .child(list_area)
            .child(self.h_divider())
            .child(footer);
        let list_col = if narrow {
            list_col.grow(1.0).shrink()
        } else {
            list_col.w(sidebar_list_width(s, window_width))
        };
        let combined = row()
            .key("sidebar")
            .h_full()
            .child(folder_rail)
            .child(self.v_divider())
            .child(list_col);
        if narrow {
            combined.w_full()
        } else {
            combined.w(sidebar_total_width(s, window_width))
        }
    }

    fn settings_option<T: Copy + PartialEq + 'static>(
        self,
        key: String,
        label: &'static str,
        current: T,
        choice: T,
        on_select: impl Fn(&mut State, T) + 'static,
    ) -> El {
        let chosen = current == choice;
        let fg = if chosen { self.teal } else { self.ink };
        let mut opt = row()
            .key(key)
            .role("button")
            .label(label)
            .a11y_selected(chosen)
            .min_h(44.0)
            .min_w(44.0)
            .px(14.0)
            .center_y()
            .gap(8.0)
            .radius(8.0)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .border(
                1.0,
                Color::srgb(if chosen { self.teal } else { self.divider }),
            )
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.06))
            .on_press(move |s: &mut State| {
                s.settings_status = None;
                on_select(s, choice);
                s.save_settings();
            })
            .child(self.name_text(label, fg));
        if chosen {
            opt = opt.child(self.name_text("✓", self.teal));
        }
        opt
    }

    fn diagnostics_row(self, label: &'static str, value: String) -> El {
        col().w_full().child(
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .justify_between()
                .child(self.meta_text(label, self.muted))
                .child(self.tabular_meta_text(value, self.ink)),
        )
    }

    fn diagnostics_view(self, s: &State, pane_width: f32) -> El {
        let diag = &s.diagnostics;
        let latest = diag.latest();
        let sys = diag.sys();
        let cpu_values: Vec<f32> = diag.samples().iter().map(|sm| sm.cpu_pct).collect();
        let has_footprint = latest.and_then(|l| l.footprint_bytes).is_some();
        let mem_values: Vec<f32> = diag
            .samples()
            .iter()
            .filter_map(|sm| {
                if has_footprint {
                    sm.footprint_bytes.map(|b| b as f32 / (1024.0 * 1024.0))
                } else {
                    Some(sm.rss_kib as f32 / 1024.0)
                }
            })
            .collect();
        let cpu_text = latest.map_or_else(
            || "Not sampled".to_owned(),
            |l| format!("{:.1}%", l.cpu_pct),
        );
        let rss_bytes = latest.map_or(0, |l| l.rss_kib.saturating_mul(1024));
        let peak_rss_bytes = diag.peak_rss_kib().saturating_mul(1024);
        let rss_text = if latest.is_some() {
            diagnostics::format_bytes_short(rss_bytes)
        } else {
            "Not sampled".to_owned()
        };
        let fp_text = latest
            .and_then(|l| l.footprint_bytes)
            .map_or_else(|| "Unavailable".to_owned(), diagnostics::format_bytes_short);
        let peak_fp_text = diag
            .peak_footprint_bytes()
            .map_or_else(|| "Unavailable".to_owned(), diagnostics::format_bytes_short);
        let mem_card_title = if has_footprint {
            "Memory (footprint)"
        } else {
            "Memory (RSS)"
        };
        let mem_primary_text = if has_footprint {
            fp_text.clone()
        } else {
            rss_text.clone()
        };
        let mem_subtitle = if has_footprint {
            format!("Peak {peak_fp_text} · RSS {rss_text}")
        } else {
            format!(
                "Footprint unavailable · Peak RSS {}",
                diagnostics::format_bytes_short(peak_rss_bytes)
            )
        };
        let total_ram_text = sys
            .total_ram_bytes
            .map_or_else(|| "Unavailable".to_owned(), diagnostics::format_bytes_short);
        let mem_max_hint = sys
            .total_ram_bytes
            .map(|b| (b / (1024 * 1024)).max(1) as f32)
            .unwrap_or_else(|| {
                let peak = if has_footprint {
                    diag.peak_footprint_bytes().unwrap_or(0) as f32 / (1024.0 * 1024.0)
                } else {
                    diag.peak_rss_kib() as f32 / 1024.0
                };
                peak.max(64.0)
            });
        let two_col = pane_width >= 560.0;
        let spark_fill = Color::srgb(self.teal).alpha(0.16);
        let spark_stroke = Color::srgb(self.teal);
        let cpu_card = col()
            .key("diag-cpu-card")
            .shrink()
            .padding(14.0)
            .gap(8.0)
            .radius(12.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(self.name_text("CPU", self.ink))
                    .child(self.tabular_meta_text(cpu_text.clone(), self.teal)),
            )
            .child(self.small_meta_text(
                format!("{} cores · PID {}", sys.cores, diag.pid()),
                self.muted,
            ))
            .child(diagnostics::sparkline(
                &cpu_values,
                100.0,
                spark_stroke,
                spark_fill,
                56.0,
            ));
        let mem_card = col()
            .key("diag-mem-card")
            .shrink()
            .padding(14.0)
            .gap(8.0)
            .radius(12.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(self.name_text(mem_card_title, self.ink))
                    .child(self.tabular_meta_text(
                        format!("{mem_primary_text} / {total_ram_text}"),
                        self.teal,
                    )),
            )
            .child(self.small_meta_text(mem_subtitle, self.muted))
            .child(diagnostics::sparkline(
                &mem_values,
                mem_max_hint,
                spark_stroke,
                spark_fill,
                56.0,
            ));
        let cards = if two_col {
            row()
                .w_full()
                .gap(12.0)
                .child(cpu_card.grow(1.0))
                .child(mem_card.grow(1.0))
        } else {
            col()
                .w_full()
                .gap(12.0)
                .child(cpu_card.w_full())
                .child(mem_card.w_full())
        };
        let live_label = if s.diagnostics_paused {
            "Paused"
        } else {
            "Live (2s)"
        };
        let live_color = if s.diagnostics_paused {
            self.muted
        } else {
            self.teal
        };
        let mut header_row = row().w_full().px(16.0).py(10.0).gap(8.0).center_y().child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(
                    text("Resources & Diagnostics")
                        .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                        .color(Color::srgb(self.ink))
                        .key("diagnostics-title"),
                )
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            self.small_meta_text(format!("up {}", diag.uptime_text()), self.muted)
                                .key("diagnostics-uptime"),
                        )
                        .child(
                            self.small_meta_text(live_label, live_color)
                                .key("diagnostics-live-badge")
                                .live_region(LiveRegion::Polite),
                        ),
                ),
        );
        if let Some(status) = s.diagnostics_status {
            header_row = header_row.child(
                self.small_meta_text(status, self.teal)
                    .key("diagnostics-status")
                    .live_region(LiveRegion::Polite),
            );
        }
        let toggle_text = if s.diagnostics_paused {
            "Resume"
        } else {
            "Pause"
        };
        let toggle_a11y = if s.diagnostics_paused {
            "Resume live updates"
        } else {
            "Pause live updates"
        };
        header_row = header_row
            .child(
                row()
                    .key("Toggle diagnostics live")
                    .role("button")
                    .label(toggle_a11y)
                    .min_h(44.0)
                    .min_w(44.0)
                    .px(10.0)
                    .center()
                    .radius(8.0)
                    .border(1.0, Color::srgb(self.divider))
                    .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(self.ink).alpha(0.06))
                    .on_press(|s: &mut State| s.toggle_diagnostics_live())
                    .child(self.name_text(toggle_text, self.ink)),
            )
            .child(self.icon_button(
                "Refresh diagnostics",
                "Refresh diagnostics",
                IconKind::Retry,
                true,
                false,
                false,
                |s, _| s.refresh_diagnostics(),
            ))
            .child(self.icon_button(
                "Close diagnostics",
                "Close diagnostics",
                IconKind::Close,
                true,
                true,
                false,
                State::close_diagnostics,
            ));
        let header = col()
            .key("diagnostics-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(header_row)
            .child(self.h_divider());
        let mut body = col()
            .key("diagnostics-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(16.0)
            .gap(12.0)
            .child(cards);
        if let (Some(used), Some(total)) = (sys.disk_used_bytes, sys.disk_total_bytes)
            && total > 0
        {
            let free = total.saturating_sub(used);
            let ratio = (used as f64 / total as f64).clamp(0.0, 1.0) as f32;
            body = body.child(
                col()
                    .key("diag-disk-card")
                    .w_full()
                    .padding(14.0)
                    .gap(8.0)
                    .radius(12.0)
                    .fill(Color::srgb(self.side))
                    .border(1.0, Color::srgb(self.divider))
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .justify_between()
                            .child(self.name_text(
                                format!("Disk {} free", diagnostics::format_bytes_short(free)),
                                self.ink,
                            ))
                            .child(self.tabular_meta_text(
                                format!(
                                    "{} / {}",
                                    diagnostics::format_bytes_short(used),
                                    diagnostics::format_bytes_short(total)
                                ),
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
        let active_msgs = s.selected.map_or(0, |c| {
            let end = s.total(c) - s.page * MAX_WINDOW;
            end - end.saturating_sub(MAX_WINDOW)
        });
        let drafts_count = s
            .drafts
            .values()
            .filter(|d| !d.text.trim().is_empty())
            .count()
            + usize::from(!s.draft.text.trim().is_empty());
        let table = col()
            .key("diag-table")
            .w_full()
            .radius(12.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(self.diagnostics_row("Process", "TeleRush Rune (Demo)".to_owned()))
            .child(self.h_divider())
            .child(self.diagnostics_row("CPU", cpu_text))
            .child(self.h_divider())
            .child(self.diagnostics_row("Physical footprint", fp_text))
            .child(self.h_divider())
            .child(self.diagnostics_row("Peak footprint", peak_fp_text))
            .child(self.h_divider())
            .child(self.diagnostics_row(
                "Resident (RSS)",
                format!(
                    "{rss_text} (peak {})",
                    diagnostics::format_bytes_short(peak_rss_bytes)
                ),
            ))
            .child(self.h_divider())
            .child(self.diagnostics_row("Physical memory", total_ram_text))
            .child(self.h_divider())
            .child(self.diagnostics_row("Samples", diag.sample_count().to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row("Chats", (CHAT_COUNT + s.custom_chats.len()).to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row("Active window messages", active_msgs.to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row("Drafts", drafts_count.to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row(
                "Pinned / Muted / Archived",
                format!(
                    "{} / {} / {}",
                    s.pinned.len(),
                    s.muted.len(),
                    s.archived.len()
                ),
            ))
            .child(self.h_divider())
            .child(self.diagnostics_row(
                "Active config",
                format!(
                    "{} · {} · {} · {}",
                    s.appearance.name(),
                    s.text_size.name(),
                    s.density.name(),
                    s.sidebar_width.name()
                ),
            ));
        body = body.child(table);
        col()
            .key("diagnostics")
            .grow(1.0)
            .shrink()
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_diagnostics)
            .child(header)
            .child(body)
    }

    fn settings_view(self, s: &State) -> El {
        let header = col()
            .key("settings-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(
                row()
                    .w_full()
                    .px(16.0)
                    .py(10.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .child(
                        text("Settings")
                            .font(TextStyle::new(18.0 * self.scale, 650.0).lh(24.0 * self.scale))
                            .color(Color::srgb(self.ink))
                            .key("settings-title"),
                    )
                    .child(self.icon_button(
                        "Done",
                        "Done",
                        IconKind::Close,
                        true,
                        true,
                        false,
                        State::close_settings,
                    )),
            )
            .child(self.h_divider());
        let body = col()
            .key("settings-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(16.0)
            .gap(16.0)
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Appearance", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-appearance-System".into(),
                                "System",
                                s.appearance,
                                Appearance::System,
                                |s, v| s.appearance = v,
                            ))
                            .child(self.settings_option(
                                "settings-appearance-Light".into(),
                                "Light",
                                s.appearance,
                                Appearance::Light,
                                |s, v| s.appearance = v,
                            ))
                            .child(self.settings_option(
                                "settings-appearance-Dark".into(),
                                "Dark",
                                s.appearance,
                                Appearance::Dark,
                                |s, v| s.appearance = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Text size", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-text-Small".into(),
                                "Small",
                                s.text_size,
                                TextScale::Small,
                                |s, v| s.text_size = v,
                            ))
                            .child(self.settings_option(
                                "settings-text-Default".into(),
                                "Default",
                                s.text_size,
                                TextScale::Default,
                                |s, v| s.text_size = v,
                            ))
                            .child(self.settings_option(
                                "settings-text-Large".into(),
                                "Large",
                                s.text_size,
                                TextScale::Large,
                                |s, v| s.text_size = v,
                            ))
                            .child(self.settings_option(
                                "settings-text-Extra Large".into(),
                                "Extra Large",
                                s.text_size,
                                TextScale::ExtraLarge,
                                |s, v| s.text_size = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Message density", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-density-Comfortable".into(),
                                "Comfortable",
                                s.density,
                                Density::Comfortable,
                                |s, v| s.density = v,
                            ))
                            .child(self.settings_option(
                                "settings-density-Compact".into(),
                                "Compact",
                                s.density,
                                Density::Compact,
                                |s, v| s.density = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Sidebar width", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-width-Compact".into(),
                                "Compact (240 pt)",
                                s.sidebar_width,
                                SidebarWidth::Compact,
                                |s, v| s.sidebar_width = v,
                            ))
                            .child(self.settings_option(
                                "settings-width-Standard".into(),
                                "Standard (280 pt)",
                                s.sidebar_width,
                                SidebarWidth::Standard,
                                |s, v| s.sidebar_width = v,
                            ))
                            .child(self.settings_option(
                                "settings-width-Wide".into(),
                                "Wide (340 pt)",
                                s.sidebar_width,
                                SidebarWidth::Wide,
                                |s, v| s.sidebar_width = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Send shortcut", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-send-Return".into(),
                                "Return sends",
                                s.send_shortcut,
                                SendShortcut::ReturnSends,
                                |s, v| s.send_shortcut = v,
                            ))
                            .child(self.settings_option(
                                "settings-send-CmdReturn".into(),
                                "Cmd+Return sends",
                                s.send_shortcut,
                                SendShortcut::CmdReturnSends,
                                |s, v| s.send_shortcut = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .flex_wrap()
                    .center_y()
                    .child(
                        row()
                            .key("Reset to defaults")
                            .role("button")
                            .label("Reset to defaults")
                            .min_h(44.0)
                            .px(14.0)
                            .center()
                            .radius(8.0)
                            .border(1.0, Color::srgb(self.divider))
                            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                            .focusable(true)
                            .tab_always(true)
                            .press_on_return()
                            .hover(Color::srgb(self.ink).alpha(0.06))
                            .on_press(|s: &mut State| s.reset_settings())
                            .child(self.name_text("Reset to defaults", self.ink)),
                    )
                    .child(
                        self.meta_text(s.settings_status.unwrap_or(""), self.teal)
                            .key("settings-status")
                            .live_region(LiveRegion::Polite),
                    ),
            );
        col()
            .key("settings")
            .grow(1.0)
            .shrink()
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_settings)
            .child(header)
            .child(body)
    }

    fn viewer_view(self, s: &State, attachment: &DemoAttachment, dark: bool) -> El {
        let sel = self.selection_fill();
        let mut meta_parts = vec![attachment.mime_type.clone(), format_bytes(attachment.size)];
        if let Some((w, h)) = attachment.dimensions {
            meta_parts.push(format!("{w}×{h}"));
        }
        let mut header_row = row().w_full().px(16.0).py(10.0).gap(8.0).center_y().child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(
                    text(attachment.file_name.clone())
                        .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                        .color(Color::srgb(self.ink))
                        .key("viewer-title")
                        .selectable(true)
                        .selection_color(sel),
                )
                .child(
                    self.small_meta_text(meta_parts.join(" · "), self.muted)
                        .key("viewer-meta")
                        .selectable(true)
                        .selection_color(sel),
                ),
        );
        if let Some(preview) = &attachment.text_preview {
            let copy_text = preview.clone();
            if s.viewer_copied {
                header_row = header_row.child(
                    self.small_meta_text("Copied", self.teal)
                        .key("viewer-copied-status")
                        .live_region(LiveRegion::Polite),
                );
            }
            header_row = header_row.child(self.icon_button(
                "Copy attachment text",
                "Copy text",
                IconKind::Copy,
                true,
                false,
                false,
                move |s, tx| {
                    tx.copy(copy_text.clone());
                    s.viewer_copied = true;
                },
            ));
        }
        header_row = header_row.child(self.icon_button(
            "Close viewer",
            "Close viewer",
            IconKind::Close,
            true,
            true,
            false,
            State::close_viewer,
        ));
        let header = col()
            .key("viewer-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(header_row)
            .child(self.h_divider());
        let content = if let Some(preview) = &attachment.text_preview {
            col()
                .key("viewer-text")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .selection_group(true)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(16.0)
                .child(
                    self.mono_text(preview, self.ink)
                        .w_full()
                        .wrap()
                        .selectable(true)
                        .selection_color(sel),
                )
        } else if attachment.mime_type == "image/png" {
            col()
                .key("viewer-image")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(24.0)
                .gap(12.0)
                .center()
                .child(
                    row()
                        .radius(10.0)
                        .border(1.0, Color::srgb(self.divider))
                        .child(
                            row()
                                .size(320.0, 180.0)
                                .pixels(&procedural_wireframe_pixels(dark))
                                .label("Demo wireframe preview"),
                        ),
                )
                .child(
                    self.name_text(attachment.file_name.clone(), self.ink)
                        .selectable(true)
                        .selection_color(sel),
                )
                .child(
                    self.meta_text(meta_parts.join(" · "), self.muted)
                        .selectable(true)
                        .selection_color(sel),
                )
        } else {
            col()
                .key("viewer-binary")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(24.0)
                .gap(8.0)
                .center()
                .child(self.name_text(attachment.file_name.clone(), self.ink))
                .child(self.meta_text(meta_parts.join(" · "), self.muted))
                .child(self.meta_text(
                    "Binary file preview not available for this demo attachment.",
                    self.muted,
                ))
        };
        col()
            .key("attachment-viewer")
            .grow(1.0)
            .shrink()
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_viewer)
            .child(header)
            .child(content)
    }

    fn render_rich_body(self, index: usize, body: &str) -> El {
        let sel = self.selection_fill();
        let blocks = parse_rich_blocks(body);
        if blocks.len() == 1
            && let RichBlock::Text(t) = &blocks[0]
            && !t.contains('`')
            && !t.contains("http://")
            && !t.contains("https://")
        {
            return self
                .msg_text(t, self.ink)
                .key("body")
                .shrink()
                .wrap_anywhere()
                .selectable(true)
                .selection_color(sel);
        }
        let mut container = col().key("body").gap(6.0).shrink();
        for (bi, block) in blocks.into_iter().enumerate() {
            match block {
                RichBlock::CodeBlock(code) => {
                    container = container.child(
                        col()
                            .key(format!("code-block-{index}-{bi}"))
                            .shrink()
                            .px(10.0)
                            .py(8.0)
                            .radius(8.0)
                            .fill(Color::srgb(self.paper))
                            .border(1.0, Color::srgb(self.divider))
                            .child(
                                self.mono_text(code, self.ink)
                                    .shrink()
                                    .wrap_anywhere()
                                    .selectable(true)
                                    .selection_color(sel),
                            ),
                    );
                }
                RichBlock::Text(txt) => {
                    let spans = parse_inline_spans(&txt);
                    let mut content = String::new();
                    let mut spans_vec = Vec::new();
                    let mut links = Vec::new();
                    for (si, span) in spans.into_iter().enumerate() {
                        match span {
                            InlineSpan::Plain(p) => content.push_str(&p),
                            InlineSpan::Code(c) => {
                                let start = content.len();
                                content.push_str(&c);
                                let end = content.len();
                                spans_vec.push(
                                    Span::new(start, end)
                                        .mono()
                                        .size(13.0 * self.scale)
                                        .bg(Color::srgb(self.paper), 3.0),
                                );
                            }
                            InlineSpan::Url(url) => {
                                let start = content.len();
                                content.push_str(&url);
                                let end = content.len();
                                let link_id = format!("link-{index}-{bi}-{si}");
                                spans_vec.push(
                                    Span::new(start, end)
                                        .color(Color::srgb(self.teal))
                                        .weight(500.0),
                                );
                                links.push((start..end, link_id, url));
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
                    .selection_color(sel)
                    .wrap_anywhere()
                    .shrink();
                    if !links.is_empty() {
                        let mut url_map = Vec::with_capacity(links.len());
                        for (range, link_id, url) in links {
                            p = p.link(
                                Link::new(range, link_id.clone())
                                    .href(url.clone())
                                    .label(format!("Open link {url}"))
                                    .hover(
                                        LinkPaint::new()
                                            .underline(Color::srgb(self.teal))
                                            .bg(Color::srgb(self.teal).alpha(0.10)),
                                    )
                                    .focused(LinkPaint::new().ring(Color::srgb(self.teal), 2.0)),
                            );
                            url_map.push((link_id, url));
                        }
                        p = p.on_link(move |s: &mut State, id, tx| {
                            if let Some((_, url)) = url_map.iter().find(|(k, _)| k == id) {
                                s.open_link_confirm(url.clone(), id.to_owned(), tx);
                            }
                        });
                    }
                    container = container.child(p);
                }
            }
        }
        container
    }

    fn info_panel(self, s: &State, chat: usize, narrow: bool) -> El {
        let pinned = s.pinned.contains(&chat);
        let muted = s.muted.contains(&chat);
        let archived = s.archived.contains(&chat);
        let unread = s.message_count_unread(chat);
        let mut shared_files: Vec<(usize, DemoAttachment)> = Vec::new();
        if chat < CHAT_COUNT {
            for idx in [HISTORY - 3, HISTORY - 6, HISTORY - 10] {
                if let Some(att) = fixture_attachment(chat, idx) {
                    shared_files.push((idx, att));
                }
            }
        }
        if let Some(sent) = s.sent.get(&chat) {
            for (offset, msg) in sent.iter().enumerate() {
                if let Some(att) = &msg.attachment {
                    shared_files.push((HISTORY + offset, att.clone()));
                }
            }
        }
        let header = col()
            .key("info-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(
                row()
                    .w_full()
                    .px(16.0)
                    .py(10.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .child(
                        text("Chat Info")
                            .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                            .color(Color::srgb(self.ink)),
                    )
                    .child(self.icon_button(
                        "Close info",
                        "Close info",
                        IconKind::Close,
                        true,
                        true,
                        false,
                        State::close_info,
                    )),
            )
            .child(self.h_divider());
        let mut status_parts = Vec::new();
        if let Some(kind_label) = demo_chat_kind_label(chat) {
            status_parts.push(kind_label.to_owned());
        }
        if demo_is_community(chat) {
            status_parts.push(format!("{} topics", DEMO_TOPICS.len()));
        }
        if pinned {
            status_parts.push("Pinned".to_owned());
        }
        if muted {
            status_parts.push("Muted".to_owned());
        }
        if archived {
            status_parts.push("Archived".to_owned());
        }
        if unread > 0 {
            status_parts.push(format!("{unread} unread"));
        }
        let status_line = if status_parts.is_empty() {
            "Active local demo chat".to_owned()
        } else {
            status_parts.join(" · ")
        };
        let mut body = col()
            .key("info-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(16.0)
            .gap(12.0)
            .child(
                self.name_text(chat_title_for(s, chat), self.ink)
                    .selectable(true)
                    .selection_color(self.selection_fill()),
            )
            .child(self.meta_text(status_line, self.muted))
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .flex_wrap()
                    .child(self.icon_button(
                        "Info pin",
                        if pinned { "Unpin" } else { "Pin" },
                        if pinned {
                            IconKind::Pinned
                        } else {
                            IconKind::Pin
                        },
                        true,
                        false,
                        pinned,
                        move |s, _| s.toggle_pin(chat),
                    ))
                    .child(self.icon_button(
                        "Info mute",
                        if muted { "Unmute" } else { "Mute" },
                        if muted {
                            IconKind::Unmute
                        } else {
                            IconKind::Mute
                        },
                        true,
                        false,
                        muted,
                        move |s, _| s.toggle_mute(chat),
                    ))
                    .child(self.icon_button(
                        "Info archive",
                        if archived { "Unarchive" } else { "Archive" },
                        if archived {
                            IconKind::Unarchive
                        } else {
                            IconKind::Archive
                        },
                        true,
                        false,
                        archived,
                        move |s, _| s.toggle_archive(chat),
                    ))
                    .child(self.icon_button(
                        "Info find",
                        "Find",
                        IconKind::Search,
                        true,
                        false,
                        false,
                        |s, tx| {
                            s.info_open = false;
                            s.find_open = true;
                            tx.focus_when_shown("find-in-chat", true);
                        },
                    )),
            )
            .child(self.h_divider())
            .child(self.name_text("Shared files", self.ink));
        if shared_files.is_empty() {
            body = body.child(self.meta_text("No shared files yet.", self.muted));
        } else {
            for (idx, att) in shared_files {
                let view_key = format!("info-view-{idx}");
                let view_key_cb = view_key.clone();
                let att_cb = att.clone();
                body = body.child(
                    row()
                        .key(format!("shared-file-{idx}"))
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .justify_between()
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .gap(1.0)
                                .child(self.name_text(att.file_name, self.ink).truncate())
                                .child(self.small_meta_text(
                                    format!("{} · {}", att.mime_type, format_bytes(att.size)),
                                    self.muted,
                                )),
                        )
                        .child(
                            self.icon_button(
                                "info-view",
                                "View attachment",
                                IconKind::View,
                                true,
                                false,
                                false,
                                move |s, tx| {
                                    s.open_viewer(att_cb.clone(), view_key_cb.clone(), tx);
                                },
                            )
                            .key(view_key),
                        ),
                );
            }
        }
        let panel = col()
            .key("info-panel")
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_info)
            .child(header)
            .child(body);
        if narrow {
            panel.grow(1.0).shrink()
        } else {
            panel.w(280.0).shrink()
        }
    }

    fn bubble(
        self,
        s: &State,
        chat: usize,
        start: usize,
        end: usize,
        index: usize,
        active_match: Option<usize>,
    ) -> El {
        if s.deleted_messages.contains(&(chat, index)) {
            return col().w_full();
        }
        let mine = is_outgoing(index);
        let day = msg_day_offset(index);
        let show_date_divider = index == start || msg_day_offset(index - 1) != day;
        let same = index > start && is_outgoing(index - 1) == mine && !show_date_divider;
        let (body, quote) = message_body_and_quote(s, chat, index);
        let attachment = if index < HISTORY {
            fixture_attachment(chat, index)
        } else {
            s.sent[&chat][index - HISTORY].attachment.clone()
        };
        let sender = if mine {
            "You".to_owned()
        } else {
            chat_title_for(s, chat)
        };
        let time_str = msg_time(index);
        let edited =
            (index < HISTORY && index % 11 == 4) || s.edited_overrides.contains_key(&(chat, index));
        let status = if mine {
            if index >= HISTORY {
                Some("Local")
            } else if index < HISTORY - 2 {
                Some("✓✓ Read")
            } else {
                Some("✓ Sent")
            }
        } else {
            None
        };
        let mut footer_parts = Vec::new();
        if edited {
            footer_parts.push("Edited");
        }
        footer_parts.push(&time_str);
        if let Some(st) = status {
            footer_parts.push(st);
        }
        let footer_label = footer_parts.join(" · ");
        let is_active_match = active_match == Some(index);
        let is_selected = s.selected_message == Some(index);
        let (pad_x, pad_y) = s.density.bubble_padding();
        let mut item = col()
            .key(format!("bubble-{index}"))
            .role("button")
            .label(format!("{sender}: {body}, {footer_label}"))
            .a11y_selected(is_selected)
            .max_w(MAX_BUBBLE_WIDTH * self.scale)
            .shrink()
            .px(pad_x)
            .py(pad_y)
            .gap(4.0)
            .radius(14.0)
            .fill(Color::srgb(if mine { self.selected } else { self.side }))
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State| {
                s.selected_message = if s.selected_message == Some(index) {
                    None
                } else {
                    Some(index)
                };
            })
            .on_secondary_press(move |s: &mut State, p, tx: &mut Tx| {
                s.open_message_context_menu(chat, index, p, tx);
            });
        if is_selected {
            item = item.on_escape(|s: &mut State, _| s.selected_message = None);
        }
        if is_active_match {
            item = item.border(2.0, Color::srgb(self.teal));
        } else if !mine {
            item = item.border(1.0, Color::srgb(self.divider));
        }
        if !same {
            item = item.child(
                self.meta_text(&sender, if mine { self.teal } else { self.muted })
                    .font(TextStyle::new(13.0 * self.scale, 600.0).lh(18.0 * self.scale))
                    .key("sender")
                    .selectable(true)
                    .selection_color(self.selection_fill()),
            );
        }
        if let Some(q) = quote {
            item = item.child(
                row()
                    .key("quoted-reply")
                    .gap(8.0)
                    .center_y()
                    .child(
                        col()
                            .w(2.0)
                            .h(16.0 * self.scale)
                            .fill(Color::srgb(self.teal)),
                    )
                    .child(
                        self.meta_text(format!("{}: {}", q.sender, q.snippet), self.muted)
                            .shrink()
                            .wrap_anywhere()
                            .selectable(true)
                            .selection_color(self.selection_fill()),
                    ),
            );
        }
        if !body.is_empty() {
            item = item.child(self.render_rich_body(index, &body));
        }
        if let Some(att) = attachment {
            let mut att_meta = vec![att.mime_type.clone(), format_bytes(att.size)];
            if let Some((w, h)) = att.dimensions {
                att_meta.push(format!("{w}×{h}"));
            }
            let view_key = format!("view-attachment-{index}");
            let view_key_cb = view_key.clone();
            let att_for_cb = att.clone();
            item = item.child(
                row()
                    .key(format!("attachment-{index}"))
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(8.0)
                    .fill(Color::srgb(self.paper))
                    .border(1.0, Color::srgb(self.divider))
                    .child(
                        col()
                            .shrink()
                            .gap(1.0)
                            .child(
                                self.name_text(att.file_name, self.ink)
                                    .selectable(true)
                                    .selection_color(self.selection_fill()),
                            )
                            .child(
                                self.small_meta_text(att_meta.join(" · "), self.muted)
                                    .selectable(true)
                                    .selection_color(self.selection_fill()),
                            ),
                    )
                    .child(
                        self.icon_button(
                            "view-attachment",
                            "View attachment",
                            IconKind::View,
                            true,
                            false,
                            false,
                            move |s, tx| {
                                s.open_viewer(att_for_cb.clone(), view_key_cb.clone(), tx);
                            },
                        )
                        .key(view_key),
                    ),
            );
        }
        item = item.child(
            row().w_full().justify_end().child(
                self.small_meta_text(footer_label, self.muted)
                    .key("msg-meta"),
            ),
        );
        let mut stack = col()
            .gap(4.0)
            .max_w(MAX_BUBBLE_WIDTH * self.scale)
            .shrink()
            .child(item);
        if mine {
            stack = stack.items_end();
        }
        if is_selected {
            let reply_sender = sender.clone();
            let reply_snippet = make_snippet(&body);
            let copy_body = body.clone();
            let edit_body = body.clone();
            let copied = s.copied_index == Some(index);
            let confirming_delete = s.confirm_delete == Some(index);
            let mut bubble_actions = row()
                .key(format!("actions-{index}"))
                .gap(4.0)
                .flex_wrap()
                .center_y()
                .child(
                    self.icon_button(
                        "reply-action",
                        "Reply",
                        IconKind::Reply,
                        true,
                        false,
                        false,
                        move |s: &mut State, tx: &mut Tx| {
                            s.reply_to = Some(ReplyQuote {
                                sender: reply_sender.clone(),
                                snippet: reply_snippet.clone(),
                            });
                            s.selected_message = None;
                            tx.focus(field_key(chat), true);
                        },
                    )
                    .key(format!("reply-{index}")),
                )
                .child(
                    self.icon_button(
                        "copy-action",
                        "Copy message",
                        IconKind::Copy,
                        true,
                        false,
                        false,
                        move |s: &mut State, tx: &mut Tx| {
                            tx.copy(copy_body.clone());
                            s.copied_index = Some(index);
                        },
                    )
                    .key(format!("copy-{index}")),
                );
            if mine {
                bubble_actions = bubble_actions.child(
                    self.icon_button(
                        "edit-action",
                        "Edit message",
                        IconKind::Edit,
                        true,
                        false,
                        false,
                        move |s: &mut State, tx: &mut Tx| {
                            s.start_edit(index, edit_body.clone(), tx);
                        },
                    )
                    .key(format!("edit-{index}")),
                );
                if confirming_delete {
                    bubble_actions = bubble_actions
                        .child(self.meta_text("Delete this message?", self.ink))
                        .child(
                            self.button("Delete", true, true, move |s, _| {
                                s.confirm_delete_message(index);
                            })
                            .key(format!("confirm-delete-{index}")),
                        )
                        .child(
                            self.button("Cancel", true, false, |s, _| {
                                s.confirm_delete = None;
                            })
                            .key(format!("cancel-delete-{index}")),
                        );
                } else {
                    bubble_actions = bubble_actions.child(
                        self.icon_button(
                            "delete-action",
                            "Delete message",
                            IconKind::Delete,
                            true,
                            false,
                            false,
                            move |s: &mut State, _| {
                                s.confirm_delete = Some(index);
                            },
                        )
                        .key(format!("delete-{index}")),
                    );
                }
            }
            if copied {
                bubble_actions = bubble_actions.child(
                    self.meta_text("Copied", self.teal)
                        .key("copied-status")
                        .live_region(LiveRegion::Polite),
                );
            }
            stack = stack.child(bubble_actions);
        }
        let line = row().w_full();
        let line = if mine { line.justify_end() } else { line };
        let mut row_col = col().w_full().px(16.0);
        if show_date_divider {
            row_col = row_col.child(
                row()
                    .key(format!("date-divider-{day}"))
                    .w_full()
                    .py(10.0)
                    .gap(10.0)
                    .center_y()
                    .child(row().grow(1.0).h(1.0).fill(Color::srgb(self.divider)))
                    .child(self.small_meta_text(format_demo_date(day), self.muted))
                    .child(row().grow(1.0).h(1.0).fill(Color::srgb(self.divider))),
            );
        }
        row_col
            .pt(if index == start && !show_date_divider {
                12.0
            } else if show_date_divider {
                0.0
            } else if same {
                4.0
            } else {
                s.density.speaker_gap()
            })
            .pb(if index + 1 == end { 12.0 } else { 0.0 })
            .child(line.child(stack))
    }

    fn composer(self, s: &State, chat: usize, conv_width: f32) -> El {
        let closed_topic = demo_is_community(chat)
            && s.active_demo_topic
                .is_some_and(|tid| DEMO_TOPICS.iter().any(|t| t.id == tid && t.closed));
        if demo_is_channel(chat) || closed_topic {
            let notice = if closed_topic {
                "This topic is closed."
            } else {
                "Broadcast channel — read only."
            };
            return col().key("reply").w_full().child(self.h_divider()).child(
                row().key("composer").w_full().px(16.0).py(12.0).child(
                    self.meta_text(notice, self.muted)
                        .key("read-only")
                        .shrink()
                        .wrap_anywhere(),
                ),
            );
        }
        let stacked = conv_width < COMPOSER_STACK_WIDTH * self.scale;
        let draft_chars = s.draft.text.chars().count();
        let placeholder = if s.send_shortcut == SendShortcut::CmdReturnSends {
            "Message (Cmd+Return to send)"
        } else {
            "Message"
        };
        let field = text_input(
            &s.draft,
            TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale),
        )
        .key(field_key(chat))
        .label("Message")
        .placeholder(placeholder, Color::srgb(self.muted))
        .color(Color::srgb(self.ink))
        .w_full()
        .wrap()
        .on_edit(|s: &mut State| &mut s.draft)
        .on_key_preview(|s: &mut State, key, tx| {
            if matches!(key.key, Key::Escape) && s.editing_message.is_some() {
                s.cancel_edit(tx);
                return true;
            }
            if matches!(key.key, Key::Escape) && s.reply_to.is_some() {
                s.cancel_reply(tx);
                return true;
            }
            if matches!(key.key, Key::Enter)
                && !s.draft.is_composing()
                && s.send_shortcut == SendShortcut::CmdReturnSends
                && key.mods.cmd
            {
                s.send(tx);
                return true;
            }
            false
        })
        .on_submit(|s: &mut State, tx| {
            if s.send_shortcut == SendShortcut::CmdReturnSends {
                if !s.draft.is_composing() {
                    s.draft.insert("\n");
                }
            } else {
                s.send(tx);
            }
        });
        let input = col()
            .key("input")
            .shrink()
            .padding(11.0)
            .min_h(44.0)
            .radius(8.0)
            .fill(Color::srgb(self.side))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(auto_grow(field, 1, 5));
        let can_send = !s.draft.text.trim().is_empty() || s.pending_attachment.is_some();
        let send = self.icon_button(
            "Send",
            "Send",
            IconKind::Send,
            can_send,
            true,
            false,
            State::send,
        );
        let attach = self.icon_button(
            "Attach",
            "Attach",
            IconKind::Attach,
            true,
            false,
            false,
            |s, _| s.attach_sample(),
        );
        let mut actions = row().key("composer-actions").gap(8.0).center_y();
        if draft_chars >= CHAR_COUNTER_THRESHOLD {
            actions = actions.child(
                self.tabular_meta_text(format!("{draft_chars} / 4,096"), self.muted)
                    .key("char-counter")
                    .live_region(LiveRegion::Polite),
            );
        }
        actions = actions.child(attach).child(send);
        let bar = if stacked { col() } else { row().center_y() }
            .key("composer")
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(8.0)
            .child(if stacked {
                input.w_full()
            } else {
                input.grow(1.0)
            })
            .child(actions);
        let mut wrapper = col().key("reply").w_full().child(self.h_divider());
        if s.page > 0 {
            wrapper = wrapper.child(
                row()
                    .key("jump-to-latest-bar")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .justify_end()
                    .child(
                        row()
                            .key("Jump to latest")
                            .role("button")
                            .label("Jump to latest")
                            .min_h(44.0)
                            .min_w(44.0)
                            .px(10.0)
                            .gap(6.0)
                            .center()
                            .radius(8.0)
                            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                            .focusable(true)
                            .tab_always(true)
                            .press_on_return()
                            .hover(Color::srgb(self.ink).alpha(0.08))
                            .on_press(move |s: &mut State, tx: &mut Tx| {
                                s.page = 0;
                                s.reset_find();
                                tx.scroll_to_bottom_instant(timeline_key(chat));
                            })
                            .child(icons::render(
                                IconKind::Latest,
                                16.0 * self.scale.min(1.3),
                                Color::srgb(self.ink),
                            ))
                            .child(self.name_text("Latest", self.ink)),
                    ),
            );
        }
        if let Some(err) = s.drop_error {
            wrapper = wrapper.child(
                self.meta_text(err, self.ink)
                    .key("drop-error")
                    .px(16.0)
                    .pt(6.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        if s.editing_message.is_some() {
            wrapper = wrapper.child(
                row()
                    .key("editing-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .on_escape(State::cancel_edit)
                    .child(self.meta_text("Editing message", self.teal))
                    .child(self.icon_button(
                        "Cancel edit",
                        "Cancel edit",
                        IconKind::Close,
                        true,
                        false,
                        false,
                        State::cancel_edit,
                    )),
            );
        }
        if let Some(att) = &s.pending_attachment {
            wrapper = wrapper.child(
                row()
                    .key("pending-attachment-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .child(
                        self.meta_text(
                            format!("Attached: {} ({})", att.file_name, format_bytes(att.size)),
                            self.muted,
                        )
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                    )
                    .child(
                        self.button("Remove", true, false, |s, _| s.pending_attachment = None)
                            .key("Remove attachment"),
                    ),
            );
        }
        if let Some(q) = &s.reply_to {
            wrapper = wrapper.child(
                row()
                    .key("reply-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .on_escape(State::cancel_reply)
                    .child(
                        self.meta_text(
                            format!("Replying to {}: {}", q.sender, q.snippet),
                            self.muted,
                        )
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                    )
                    .child(self.icon_button(
                        "Cancel reply",
                        "Cancel reply",
                        IconKind::Close,
                        true,
                        false,
                        false,
                        State::cancel_reply,
                    )),
            );
        }
        if let Some(err) = s.composer_error {
            wrapper = wrapper.child(
                self.meta_text(err, self.ink)
                    .key("composer-error")
                    .px(16.0)
                    .pt(8.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        wrapper.child(bar)
    }

    fn conversation(self, s: &State, narrow: bool, conv_width: f32) -> El {
        let pane = col().key("conversation").grow(1.0).shrink().h_full();
        let Some(chat) = s.selected else {
            return pane
                .center()
                .child(
                    self.meta_text(EMPTY_SELECTION, self.muted)
                        .key("choose")
                        .padding(16.0),
                )
                .child(self.meta_text(DEMO_NOTICE, self.muted).key("demo-notice"));
        };
        if demo_is_community(chat) && s.active_demo_topic.is_none() && !s.demo_viewing_all {
            let mut header = row()
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(8.0)
                .flex_wrap()
                .center_y();
            if narrow {
                header = header.child(self.button("Chats", true, false, |s, tx| {
                    s.select_chat(None, tx);
                }));
            }
            header = header
                .child(
                    self.name_text(chat_title_for(s, chat), self.ink)
                        .key("title")
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                )
                .child(self.button("All messages", true, false, |s, tx| {
                    s.demo_viewing_all = true;
                    s.active_demo_topic = None;
                    tx.focus_when_shown(field_key(DEMO_COMMUNITY_CHAT), true);
                }));
            let mut topics_col = col()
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
            for t in &DEMO_TOPICS {
                let tid = t.id;
                let mut line1 = row().w_full().gap(6.0).center_y().child(
                    self.name_text(t.name, self.ink)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                );
                if t.is_general {
                    line1 = line1.child(self.small_meta_text("General", self.muted));
                }
                if t.closed {
                    line1 = line1.child(self.small_meta_text("Closed", self.muted));
                }
                let mut line2 = row().w_full().gap(6.0).center_y().child(
                    self.meta_text(t.preview, self.muted)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                );
                if t.unread > 0 {
                    line2 = line2.child(
                        row()
                            .px(6.0)
                            .min_h(18.0)
                            .center()
                            .radius(9.0)
                            .fill(Color::srgb(self.teal))
                            .child(self.small_meta_text(t.unread.to_string(), self.paper)),
                    );
                }
                topics_col = topics_col.child(
                    col()
                        .key(demo_topic_key(tid))
                        .role("button")
                        .label(format!("Open topic {}", t.name))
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
                        .on_press(move |s: &mut State, tx: &mut Tx| s.open_demo_topic(tid, tx))
                        .child(line1)
                        .child(line2),
                );
            }
            return pane
                .child(header)
                .child(
                    self.meta_text("Community · 3 topics", self.muted)
                        .key("topics-status")
                        .px(16.0)
                        .pb(6.0),
                )
                .child(self.h_divider())
                .child(topics_col);
        }
        let pane = if demo_is_community(chat) {
            let topic_title = s
                .active_demo_topic
                .and_then(|tid| DEMO_TOPICS.iter().find(|t| t.id == tid).map(|t| t.name))
                .unwrap_or("All messages");
            pane.on_escape(State::close_demo_topic).child(
                row()
                    .key("topic-header")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .child(self.button("Topics", true, false, State::close_demo_topic))
                    .child(
                        self.name_text(topic_title, self.teal)
                            .key("topic-title")
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    ),
            )
        } else {
            pane
        };
        let total = s.total(chat);
        let end = total - s.page * MAX_WINDOW;
        let start = end.saturating_sub(MAX_WINDOW);
        let can_older = start > 0;
        let can_newer = s.page > 0;
        let pinned = s.pinned.contains(&chat);
        let muted = s.muted.contains(&chat);
        let archived = s.archived.contains(&chat);
        let matches = if s.find_open {
            find_matches(s, chat, start, end)
        } else {
            Vec::new()
        };
        let active_match = if matches.is_empty() {
            None
        } else {
            Some(matches[s.find_index.min(matches.len() - 1)])
        };
        let mut top_row = row()
            .w_full()
            .px(16.0)
            .pt(8.0)
            .gap(6.0)
            .flex_wrap()
            .center_y();
        if narrow {
            top_row = top_row.child(
                row()
                    .key("Chats")
                    .role("button")
                    .label("Chats")
                    .min_h(44.0)
                    .min_w(44.0)
                    .px(8.0)
                    .gap(4.0)
                    .center()
                    .radius(8.0)
                    .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(self.ink).alpha(0.08))
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.select_chat(None, tx);
                    })
                    .child(icons::render(
                        IconKind::Back,
                        18.0 * self.scale.min(1.3),
                        Color::srgb(self.ink),
                    ))
                    .child(self.name_text("Chats", self.ink)),
            );
        }
        top_row = top_row
            .child(
                text(chat_title_for(s, chat))
                    .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                    .color(Color::srgb(self.ink))
                    .key("title")
                    .grow(1.0)
                    .shrink()
                    .wrap()
                    .max_lines(2)
                    .selectable(true)
                    .selection_color(self.selection_fill()),
            )
            .child(self.icon_button(
                "Older",
                "Older",
                IconKind::Up,
                can_older,
                false,
                false,
                |s, _| {
                    if let Some(chat) = s.selected {
                        let end = s.total(chat) - s.page * MAX_WINDOW;
                        if end > MAX_WINDOW {
                            s.page += 1;
                            s.reset_find();
                        }
                    }
                },
            ))
            .child(self.icon_button(
                "Newer",
                "Newer",
                IconKind::Down,
                can_newer,
                false,
                false,
                |s, _| {
                    s.page = s.page.saturating_sub(1);
                    s.reset_find();
                },
            ))
            .child(self.icon_button(
                "Latest",
                "Latest",
                IconKind::Latest,
                can_newer,
                false,
                false,
                |s, tx| {
                    s.page = 0;
                    s.reset_find();
                    if let Some(chat) = s.selected {
                        tx.scroll_to_bottom_instant(timeline_key(chat));
                    }
                },
            ))
            .child(self.icon_button(
                "Find",
                "Find",
                IconKind::Search,
                true,
                false,
                s.find_open,
                |s, tx| {
                    if s.find_open {
                        s.close_find(tx);
                    } else {
                        s.find_open = true;
                        tx.focus_when_shown("find-in-chat", true);
                    }
                },
            ))
            .child(self.icon_button(
                "Pin chat",
                if pinned { "Unpin" } else { "Pin" },
                if pinned {
                    IconKind::Pinned
                } else {
                    IconKind::Pin
                },
                true,
                false,
                pinned,
                move |s, _| s.toggle_pin(chat),
            ))
            .child(self.icon_button(
                "Mute chat",
                if muted { "Unmute" } else { "Mute" },
                if muted {
                    IconKind::Unmute
                } else {
                    IconKind::Mute
                },
                true,
                false,
                muted,
                move |s, _| s.toggle_mute(chat),
            ))
            .child(self.icon_button(
                "Archive chat",
                if archived { "Unarchive" } else { "Archive" },
                if archived {
                    IconKind::Unarchive
                } else {
                    IconKind::Archive
                },
                true,
                false,
                archived,
                move |s, _| s.toggle_archive(chat),
            ))
            .child(self.icon_button(
                "Info",
                "Info",
                IconKind::Info,
                true,
                false,
                s.info_open,
                |s, tx| {
                    if s.info_open {
                        s.close_info(tx);
                    } else {
                        s.open_info(tx);
                    }
                },
            ));
        let range = if end == 0 {
            EMPTY_CHAT.to_owned()
        } else {
            format!("{}–{} of {total}", start + 1, end)
        };
        let mut header = col()
            .key("conversation-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(top_row)
            .child(
                row()
                    .w_full()
                    .px(16.0)
                    .pb(6.0)
                    .gap(8.0)
                    .flex_wrap()
                    .center_y()
                    .child(
                        self.tabular_meta_text(format!("{range} · {DEMO_NOTICE}"), self.muted)
                            .key("range")
                            .live_region(LiveRegion::Polite),
                    ),
            );
        if s.find_open {
            let count_text = if s.find_query.text.trim().is_empty() {
                String::new()
            } else if matches.is_empty() {
                "No matches".to_owned()
            } else {
                format!(
                    "{} of {}",
                    s.find_index.min(matches.len() - 1) + 1,
                    matches.len()
                )
            };
            let has_matches = !matches.is_empty();
            let find_field = text_input(
                &s.find_query,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("find-in-chat")
            .label("Find in chat")
            .placeholder("Find in chat", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .grow(1.0)
            .shrink()
            .min_h(44.0)
            .px(10.0)
            .on_edit(|s: &mut State| &mut s.find_query)
            .on_key_preview(|s: &mut State, key, tx| {
                if matches!(key.key, Key::Escape) {
                    s.close_find(tx);
                    return true;
                }
                false
            })
            .on_submit(|s: &mut State, tx| {
                if !s.find_query.is_composing() {
                    s.step_find(true, tx);
                }
            });
            let find_box = row()
                .w_full()
                .min_h(44.0)
                .center_y()
                .grow(1.0)
                .shrink()
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider))
                .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                .child(find_field);
            header = header.child(
                row()
                    .key("find-bar")
                    .w_full()
                    .px(16.0)
                    .pb(8.0)
                    .gap(6.0)
                    .flex_wrap()
                    .center_y()
                    .child(find_box)
                    .child(
                        self.tabular_meta_text(count_text, self.muted)
                            .key("find-count")
                            .live_region(LiveRegion::Polite),
                    )
                    .child(self.icon_button(
                        "Prev",
                        "Previous match",
                        IconKind::Up,
                        has_matches,
                        false,
                        false,
                        |s, tx| s.step_find(false, tx),
                    ))
                    .child(self.icon_button(
                        "Next",
                        "Next match",
                        IconKind::Down,
                        has_matches,
                        false,
                        false,
                        |s, tx| s.step_find(true, tx),
                    ))
                    .child(self.icon_button(
                        "Close",
                        "Close find",
                        IconKind::Close,
                        true,
                        false,
                        false,
                        State::close_find,
                    )),
            );
        }
        let header = header.child(self.h_divider());
        let messages = col()
            .key("messages")
            .w_full()
            .selection_group(true)
            .virtual_rows(
                end - start,
                64.0 * self.scale,
                move |_: &State, i| format!("message-{}", start + i).into(),
                move |s, i| self.bubble(s, chat, start, end, start + i, active_match),
            );
        let timeline = col()
            .key(timeline_key(chat))
            .w_full()
            .min_h(0.0)
            .grow(1.0)
            .focusable(true)
            .tab_always(true)
            .label("Messages")
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .scroll(ScrollSpec::stick_bottom())
            .child(messages);
        let mut pane = pane
            .on_drop_files(State::on_drop_files)
            .child(header)
            .child(timeline);
        if let Some((_, ref fwd_body)) = s.forwarding {
            let body_for_send = fwd_body.clone();
            let mut picker = col()
                .key("forward-picker")
                .w_full()
                .px(16.0)
                .py(10.0)
                .gap(6.0)
                .fill(Color::srgb(self.side))
                .border(1.0, Color::srgb(self.divider))
                .on_escape(|s: &mut State, _| s.forwarding = None)
                .child(self.name_text("Forward message to…", self.ink));
            let mut row_btns = row().w_full().gap(6.0).flex_wrap();
            for target in 0..8usize {
                if demo_is_channel(target) || demo_is_community(target) {
                    continue;
                }
                let label = chat_title_for(s, target);
                let text_copy = body_for_send.clone();
                row_btns = row_btns.child(
                    row()
                        .key(format!("forward-to-{target}"))
                        .role("button")
                        .label(format!("Forward to {label}"))
                        .min_h(44.0)
                        .px(10.0)
                        .center()
                        .radius(8.0)
                        .fill(Color::srgb(self.paper))
                        .border(1.0, Color::srgb(self.divider))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .on_press(move |s: &mut State| {
                            s.sent.entry(target).or_default().push(SentMessage {
                                text: format!("Forwarded: {text_copy}"),
                                reply_to: None,
                                attachment: None,
                            });
                            s.forwarding = None;
                        })
                        .child(self.meta_text(label, self.ink)),
                );
            }
            picker = picker
                .child(row_btns)
                .child(self.button("Cancel", true, false, |s, _| s.forwarding = None));
            pane = pane.child(picker);
        }
        if let Some(url) = &s.confirm_link {
            pane = pane.child(
                row()
                    .key("confirm-link")
                    .w_full()
                    .px(16.0)
                    .py(8.0)
                    .gap(8.0)
                    .flex_wrap()
                    .center_y()
                    .fill(Color::srgb(self.side))
                    .border(1.0, Color::srgb(self.divider))
                    .on_escape(State::cancel_link_confirm)
                    .child(
                        self.meta_text(format!("Open external link? {url}"), self.ink)
                            .grow(1.0)
                            .shrink()
                            .wrap_anywhere()
                            .selectable(true)
                            .selection_color(self.selection_fill()),
                    )
                    .child(
                        self.button("Cancel", true, false, State::cancel_link_confirm)
                            .key("Cancel link"),
                    )
                    .child(
                        self.button("Open", true, true, State::confirm_open_link)
                            .key("Open link"),
                    ),
            );
        }
        pane.child(self.composer(s, chat, conv_width))
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let style = Style::for_dark(cx.system_dark(), cx.system_text_scale());
    let root = row()
        .key("demo")
        .w_full()
        .h_full()
        .fill(Color::srgb(style.paper));
    if s.empty {
        return root;
    }
    let dark = s.appearance.is_dark(cx.system_dark());
    let style = Style::for_dark(dark, cx.system_text_scale() * s.text_size.factor());
    let root = row()
        .key("demo")
        .w_full()
        .h_full()
        .fill(Color::srgb(style.paper));
    let width = cx.window_size().0;
    let narrow = width < NARROW_BREAKPOINT;
    s.last_narrow.set(narrow);
    let mut panes = root;
    if let Some(att) = &s.viewer {
        if !narrow {
            panes = panes
                .child(style.sidebar(s, narrow, width))
                .child(style.v_divider());
        }
        return panes.child(style.viewer_view(s, att, dark));
    }
    if s.diagnostics_open {
        let pane_width = if narrow {
            width
        } else {
            panes = panes
                .child(style.sidebar(s, narrow, width))
                .child(style.v_divider());
            width - sidebar_total_width(s, width) - 1.0
        };
        return panes.child(style.diagnostics_view(s, pane_width));
    }
    if s.settings_open {
        if !narrow {
            panes = panes
                .child(style.sidebar(s, narrow, width))
                .child(style.v_divider());
        }
        return panes.child(style.settings_view(s));
    }
    if s.info_open
        && let Some(chat) = s.selected
    {
        if width < INFO_DRAWER_BREAKPOINT {
            if !narrow {
                panes = panes
                    .child(style.sidebar(s, narrow, width))
                    .child(style.v_divider());
            }
            return panes.child(style.info_panel(s, chat, true));
        }
        let conv_width = width - sidebar_total_width(s, width) - 282.0;
        return panes
            .child(style.sidebar(s, false, width))
            .child(style.v_divider())
            .child(style.conversation(s, false, conv_width))
            .child(style.v_divider())
            .child(style.info_panel(s, chat, false));
    }
    if !narrow || s.selected.is_none() {
        panes = panes.child(style.sidebar(s, narrow, width));
        if !narrow {
            panes = panes.child(style.v_divider());
        }
    }
    if !narrow || s.selected.is_some() {
        let conv_width = width
            - if narrow {
                0.0
            } else {
                sidebar_total_width(s, width) + 1.0
            };
        panes = panes.child(style.conversation(s, narrow, conv_width));
    }
    panes
}

// Default to login when launched directly (including macOS LaunchServices -psn_*).
// Keep probes, benchmark flags and Rune inspection tools out of the login process.
fn login_mode(args: impl Iterator<Item = impl AsRef<std::ffi::OsStr>>) -> Result<bool, ()> {
    let mut saw_login = false;
    let mut saw_other = false;
    for arg in args {
        let arg = arg.as_ref();
        if arg == "--login" {
            if saw_login || saw_other {
                return Err(());
            }
            saw_login = true;
        } else if arg.to_str().is_some_and(|s| s.starts_with("-psn_")) {
            continue;
        } else {
            if saw_login {
                return Err(());
            }
            saw_other = true;
        }
    }
    Ok(saw_login || !saw_other)
}

fn main() {
    match login_mode(std::env::args_os().skip(1)) {
        Ok(false) => {}
        Ok(true) => return login::run(),
        Err(()) => {
            eprintln!("Use --login without any other arguments.");
            std::process::exit(2);
        }
    }
    probe::before_gui();
    let empty = std::env::args().any(|arg| arg == "--empty");
    let mut state = State::default();
    state.empty = empty;
    state.persist_settings = !empty;
    if !empty {
        state.apply_config(AppConfig::load());
    }
    let app = AppSpec::<State> {
        min_size: Some((420.0, 480.0)),
        families: ("system-ui", "ui-monospace"),
        on_key: Some(State::on_key),
        ..AppSpec::without_init("TeleRush", (1000.0, 700.0), view)
    }
    .with_state(state)
    .chrome(rune::Chrome {
        full_size_content: false,
        traffic_lights: None,
        drag_regions: false,
    });
    if !empty {
        let handle = app.handle();
        let stored = handle.clone();
        handle.update(move |s, _| s.app_handle = Some(stored));
    }
    let _ = app.try_run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, KeyEvent, Runtime};

    fn frame(rt: &mut Runtime<State>) {
        rt.frame(0.016);
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    fn key(rt: &mut Runtime<State>, key: Key) {
        rt.key(KeyEvent::from(key));
        frame(rt);
    }

    fn demo(dark: bool, size: (f32, f32), empty: bool) -> Runtime<State> {
        let mut state = State::default();
        state.empty = empty;
        let mut rt = Runtime::new(state, view, size, Env::new(dark, 2.0));
        rt.enable_key_warnings();
        frame(&mut rt);
        rt
    }

    #[test]
    fn login_is_exclusive() {
        assert_eq!(login_mode(std::iter::empty::<&str>()), Ok(true));
        assert_eq!(login_mode(["-psn_0_12345"].into_iter()), Ok(true));
        assert_eq!(login_mode(["--login"].into_iter()), Ok(true));
        assert_eq!(login_mode(["--demo"].into_iter()), Ok(false));
        assert_eq!(login_mode(["--empty"].into_iter()), Ok(false));
        assert_eq!(login_mode(["--tdlib-check"].into_iter()), Ok(false));
        assert_eq!(login_mode(["--empty", "--tdlib"].into_iter()), Ok(false));
        assert_eq!(login_mode(["--demo", "--tdlib"].into_iter()), Ok(false));
        for arg in [
            "--demo",
            "--empty",
            "--tdlib",
            "--tdlib-check",
            "--tree",
            "--snap",
            "--login",
        ] {
            assert!(login_mode([arg, "--login"].into_iter()).is_err());
            assert!(login_mode(["--login", arg].into_iter()).is_err());
        }
    }

    #[test]
    fn empty_benchmark_stays_blank() {
        let rt = demo(false, (1000.0, 700.0), true);
        assert!(rt.find("sidebar").is_none());
        assert!(rt.find("conversation").is_none());
        assert!(rt.find("demo-notice").is_none());
    }

    #[test]
    fn wide_and_narrow_layouts_isolate_drafts_and_send() {
        for dark in [false, true] {
            let mut rt = demo(dark, (1000.0, 700.0), false);
            assert!(rt.find("sidebar").is_some());
            assert!(rt.find("conversation").is_some());
            assert!(rt.find("Chats").is_none());

            rt.click("draft-0");
            key(&mut rt, Key::Text("Draft zero".into()));
            assert_eq!(rt.state.draft.text, "Draft zero");

            // Resize below 720 pt preserves draft and reveals Chats button.
            rt.set_viewport((480.0, 640.0), 2.0);
            frame(&mut rt);
            assert!(rt.find("sidebar").is_none());
            assert!(rt.find("Chats").is_some());
            assert_eq!(rt.state.draft.text, "Draft zero");

            // Return to list, switch to chat 1, verify isolated draft.
            rt.click("Chats");
            frame(&mut rt);
            assert!(rt.find("sidebar").is_some());
            assert!(rt.find("conversation").is_none());

            rt.click("chat-1");
            frame(&mut rt);
            assert_eq!(rt.state.selected, Some(1));
            assert!(rt.state.draft.text.is_empty());
            assert_eq!(rt.state.drafts[&0].text, "Draft zero");

            // Multi-line draft with Shift+Return and send via Return.
            key(&mut rt, Key::Text("Line 1".into()));
            let mut newline = KeyEvent::from(Key::Enter);
            newline.mods.shift = true;
            rt.key(newline);
            frame(&mut rt);
            key(&mut rt, Key::Text("Line 2".into()));
            assert_eq!(rt.state.draft.text, "Line 1\nLine 2");

            // IME preedit must block submit.
            rt.update(|s, tx| {
                s.draft.ime(&rune::Ime::Preedit("文".into(), None, vec![]));
                s.send(tx);
            });
            frame(&mut rt);
            assert!(!rt.state.sent.contains_key(&1));

            // Clear preedit and send once.
            rt.update(|s, tx| {
                s.draft
                    .ime(&rune::Ime::Preedit(String::new(), None, vec![]));
                s.send(tx);
            });
            frame(&mut rt);
            assert_eq!(rt.state.sent[&1][0].text, "Line 1\nLine 2");
            assert!(rt.state.draft.text.is_empty());
        }
    }

    #[test]
    fn paging_and_appearance_preserve_state() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        rt.click("draft-0");
        key(&mut rt, Key::Text("Keep me".into()));

        rt.click("Older");
        frame(&mut rt);
        assert_eq!(rt.state.page, 1);

        // Open appearance disclosure, switch to Dark, then Escape closes and restores focus.
        rt.click("Appearance");
        frame(&mut rt);
        assert!(rt.find("appearance-Dark").is_some());
        rt.click("appearance-Dark");
        frame(&mut rt);
        assert_eq!(rt.state.appearance, Appearance::Dark);
        assert!(!rt.state.appearance_open);
        assert_eq!(rt.state.page, 1);
        assert_eq!(rt.state.draft.text, "Keep me");

        rt.click("Appearance");
        frame(&mut rt);
        key(&mut rt, Key::Escape);
        assert!(!rt.state.appearance_open);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Appearance, Dark"))
        );

        rt.click("Newer");
        frame(&mut rt);
        assert_eq!(rt.state.page, 0);
        rt.click("Older");
        frame(&mut rt);
        rt.click("Latest");
        frame(&mut rt);
        assert_eq!(rt.state.page, 0);
    }

    #[test]
    fn enlarged_text_stacks_composer_actions_below_input() {
        let mut rt = demo(true, (420.0, 480.0), false);
        rt.set_system_text_scale(1.5);
        frame(&mut rt);
        rt.settle_all();
        frame(&mut rt);
        let (_, input_y) = rt.find("input").unwrap();
        let (send_x, send_y) = rt.find("Send").unwrap();
        assert!((0.0..420.0).contains(&send_x));
        assert!((input_y..480.0).contains(&send_y));
    }

    #[test]
    fn no_selection_shows_prompt_and_demo_notice() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        rt.update(|s, _| s.selected = None);
        frame(&mut rt);
        assert!(rt.find("choose").is_some());
        assert!(rt.find("demo-notice").is_some());
    }

    #[test]
    fn chat_search_filters_navigates_clears_and_preserves_drafts() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        // Save a draft and a sent message in chat 0 so preview search can match it.
        rt.click("draft-0");
        key(&mut rt, Key::Text("unique-local-marker".into()));
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.sent[&0][0].text, "unique-local-marker");
        key(&mut rt, Key::Text("Draft in zero".into()));

        // Initially no Clear button when search is empty.
        assert!(rt.find("Clear search").is_none());

        // Filter by local sent message preview (case-insensitive, trimmed).
        rt.click("search-chats");
        key(&mut rt, Key::Text("  UNIQUE-LOCAL-MARKER ".into()));
        assert!(rt.find("Clear search").is_some());
        assert!(rt.find("chat-0").is_some());
        assert!(rt.find("chat-1").is_none());

        // Empty match state.
        rt.click("Clear search");
        frame(&mut rt);
        assert!(rt.state.search.text.is_empty());
        assert!(rt.find("Clear search").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );

        rt.click("search-chats");
        key(&mut rt, Key::Text("zzzz-no-match-9999".into()));
        assert!(rt.find("no-matching-chats").is_some());

        // Escape clears non-empty query and keeps focus on search-chats.
        key(&mut rt, Key::Escape);
        assert!(rt.state.search.text.is_empty());
        assert!(rt.find("no-matching-chats").is_none());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );

        // Filter by title: "chat 42" matches 42, 420..=429.
        rt.click("search-chats");
        key(&mut rt, Key::Text("chat 42".into()));
        assert!(rt.find("chat-42").is_some());
        assert!(rt.find("chat-420").is_some());
        assert!(rt.find("chat-0").is_none());

        // Arrow Down from search focuses first filtered match (chat-42).
        key(&mut rt, Key::Down);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(id, node)| *id == tree.focus
            && node.label().is_some_and(|l| l.starts_with("Chat 42,"))));

        // Arrow Down steps through filtered list (chat-420), Up returns to chat-42, Up again returns to search.
        key(&mut rt, Key::Down);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(id, node)| *id == tree.focus
            && node.label().is_some_and(|l| l.starts_with("Chat 420,"))));
        key(&mut rt, Key::Up);
        key(&mut rt, Key::Up);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );

        // Return in search opens first match while preserving draft in chat 0.
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.selected, Some(42));
        assert!(rt.state.draft.text.is_empty());
        assert_eq!(rt.state.drafts[&0].text, "Draft in zero");
    }

    #[test]
    fn narrow_search_ime_blocks_submit() {
        let mut rt = demo(true, (480.0, 640.0), false);
        rt.click("Chats");
        frame(&mut rt);
        rt.click("search-chats");
        key(&mut rt, Key::Text("chat 7".into()));
        rt.update(|s, _| {
            s.search.ime(&rune::Ime::Preedit("文".into(), None, vec![]));
        });
        key(&mut rt, Key::Enter);
        assert!(rt.state.selected.is_none());
    }

    fn cmd_key(key: &str) -> KeyEvent {
        let mut ev = KeyEvent::from(Key::Text(key.into()));
        ev.mods.cmd = true;
        ev
    }

    #[test]
    fn find_in_chat_matches_steps_escapes_and_resets_on_switch() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        rt.click("Find");
        frame(&mut rt);
        assert!(rt.state.find_open);
        assert!(rt.find("find-in-chat").is_some());

        key(&mut rt, Key::Text("OK (0:".into()));
        assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
            n.value()
                .is_some_and(|v| v.starts_with("1 of ") && !v.contains("–"))
        }));

        rt.click("Next");
        frame(&mut rt);
        assert_eq!(rt.state.find_index, 1);

        rt.click("Prev");
        frame(&mut rt);
        assert_eq!(rt.state.find_index, 0);

        // No matches state.
        rt.update(|s, _| s.find_query.text = "zzzz-no-hit".into());
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("No matches"))
        );

        // Escape closes find bar and restores focus to Find button.
        rt.click("find-in-chat");
        key(&mut rt, Key::Escape);
        assert!(!rt.state.find_open);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Find"))
        );

        // Cmd+F reopens find, switching chats resets it.
        rt.update(|s, tx| {
            s.on_key(&cmd_key("f"), tx);
        });
        frame(&mut rt);
        assert!(rt.state.find_open);
        rt.click("chat-1");
        frame(&mut rt);
        assert!(!rt.state.find_open);
        assert!(rt.state.find_query.text.is_empty());
    }

    #[test]
    fn pin_filter_composes_with_search_and_sorts_top() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        rt.click("Filter pinned");
        frame(&mut rt);
        assert!(rt.find("no-matching-chats").is_some());

        rt.click("Filter all");
        frame(&mut rt);
        rt.click("chat-2");
        frame(&mut rt);
        rt.click("Pin chat");
        frame(&mut rt);
        assert!(rt.state.pinned.contains(&2));
        assert!(rt.find("pinned-indicator").is_some());

        // Pinned chat sorts first in FilteredChats.
        let list = FilteredChats::from_state(&rt.state);
        assert_eq!(list.get(0), Some(2));

        rt.click("Filter pinned");
        frame(&mut rt);
        assert!(rt.find("chat-2").is_some());
        assert!(rt.find("chat-0").is_none());

        // Unpin clears pinned list and shows empty state.
        rt.click("Pin chat");
        frame(&mut rt);
        assert!(rt.state.pinned.is_empty());
        assert!(rt.find("no-matching-chats").is_some());
    }

    #[test]
    fn reply_copy_shortcuts_and_char_limit() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        let bubble_key = format!("bubble-{}", HISTORY - 1);
        let first_reply = format!("reply-{}", HISTORY - 1);
        // Contextual Reply/Copy actions stay hidden until the bubble is selected.
        assert!(rt.find(&first_reply).is_none());
        rt.click(&bubble_key);
        frame(&mut rt);
        assert_eq!(rt.state.selected_message, Some(HISTORY - 1));
        assert!(rt.find(&first_reply).is_some());

        // Clicking Reply sets banner, Escape clears it and focuses composer.
        rt.click(&first_reply);
        frame(&mut rt);
        assert!(rt.state.reply_to.is_some());
        assert!(rt.state.selected_message.is_none());
        assert!(rt.find("reply-banner").is_some());

        key(&mut rt, Key::Escape);
        assert!(rt.state.reply_to.is_none());
        assert!(rt.find("reply-banner").is_none());

        // Select bubble, Reply again, and send quoted message.
        rt.click(&bubble_key);
        frame(&mut rt);
        rt.click(&first_reply);
        frame(&mut rt);
        rt.click("draft-0");
        key(&mut rt, Key::Text("Quoted answer".into()));
        key(&mut rt, Key::Enter);
        assert!(rt.state.reply_to.is_none());
        assert_eq!(rt.state.sent[&0][0].text, "Quoted answer");
        assert!(rt.state.sent[&0][0].reply_to.is_some());
        assert!(rt.find("quoted-reply").is_some());

        // Select sent bubble to reveal native Copy action.
        let sent_bubble_key = format!("bubble-{HISTORY}");
        let copy_key = format!("copy-{HISTORY}");
        assert!(rt.find(&copy_key).is_none());
        rt.click(&sent_bubble_key);
        frame(&mut rt);
        rt.click(&copy_key);
        frame(&mut rt);
        assert_eq!(rt.state.copied_index, Some(HISTORY));
        assert!(rt.find("copied-status").is_some());

        // Character counter appears at >= 3,500 chars and > 4,096 blocks send.
        rt.update(|s, _| s.draft.text = "a".repeat(3_500));
        frame(&mut rt);
        assert!(rt.find("char-counter").is_some());
        rt.update(|s, tx| {
            s.draft.text = "a".repeat(4_097);
            s.send(tx);
        });
        frame(&mut rt);
        assert_eq!(rt.state.composer_error, Some(TOO_LONG_ERROR));
        assert!(rt.find("composer-error").is_some());
        assert_eq!(rt.state.sent[&0].len(), 1);

        // Cmd+K in narrow mode returns to sidebar and targets search-chats.
        rt.set_viewport((480.0, 640.0), 2.0);
        frame(&mut rt);
        rt.update(|s, tx| {
            assert!(s.on_key(&cmd_key("k"), tx));
        });
        frame(&mut rt);
        assert!(rt.state.selected.is_none());
        assert!(rt.find("search-chats").is_some());
    }

    #[test]
    fn settings_open_close_configure_reset_and_cmd_return() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        rt.click("Settings");
        frame(&mut rt);
        assert!(rt.state.settings_open);
        assert!(rt.find("settings").is_some());

        rt.click("settings-appearance-Dark");
        frame(&mut rt);
        assert_eq!(rt.state.appearance, Appearance::Dark);

        rt.click("settings-text-Large");
        frame(&mut rt);
        assert_eq!(rt.state.text_size, TextScale::Large);

        rt.click("settings-density-Compact");
        frame(&mut rt);
        assert_eq!(rt.state.density, Density::Compact);

        rt.click("settings-send-CmdReturn");
        frame(&mut rt);
        assert_eq!(rt.state.send_shortcut, SendShortcut::CmdReturnSends);

        // Done closes Settings and restores focus to Settings button.
        rt.click("Done");
        frame(&mut rt);
        assert!(!rt.state.settings_open);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Settings"))
        );

        // In Cmd+Return mode, plain Return inserts newline and Cmd+Return sends.
        rt.click("draft-0");
        key(&mut rt, Key::Text("Hello".into()));
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.draft.text, "Hello\n");
        assert!(!rt.state.sent.contains_key(&0));

        let mut cmd_enter = KeyEvent::from(Key::Enter);
        cmd_enter.mods.cmd = true;
        rt.key(cmd_enter);
        frame(&mut rt);
        assert_eq!(rt.state.sent[&0][0].text, "Hello\n");

        // Cmd+, reopens Settings; Reset restores defaults; Escape closes.
        rt.update(|s, tx| {
            assert!(s.on_key(&cmd_key(","), tx));
        });
        frame(&mut rt);
        assert!(rt.state.settings_open);
        rt.click("Reset to defaults");
        frame(&mut rt);
        assert_eq!(rt.state.appearance, Appearance::System);
        assert_eq!(rt.state.text_size, TextScale::Default);
        assert_eq!(rt.state.density, Density::Comfortable);
        assert_eq!(rt.state.send_shortcut, SendShortcut::ReturnSends);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Settings reset to defaults."))
        );
        key(&mut rt, Key::Escape);
        assert!(!rt.state.settings_open);
    }

    #[test]
    fn metadata_date_dividers_unread_and_attachment_viewer() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        // Unread count on chat 1 clears when opened.
        assert!(rt.state.message_count_unread(1) > 0);
        rt.click("chat-1");
        frame(&mut rt);
        assert_eq!(rt.state.message_count_unread(1), 0);

        // Date divider labels and status formatting.
        assert_eq!(format_demo_date(0), "Today");
        assert_eq!(format_demo_date(-1), "Yesterday");
        assert!(rt.find("date-divider-0").is_some());

        // Fixture outgoing message shows "✓✓ Read" / "✓ Sent", newly sent shows "Local".
        assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
            n.value().is_some_and(|v| v.contains("✓✓ Read"))
                || n.label().is_some_and(|l| l.contains("✓✓ Read"))
        }));

        // Attach sample note in composer, send it, and verify "Local" status + viewer.
        rt.click("Attach");
        frame(&mut rt);
        assert!(rt.find("pending-attachment-banner").is_some());
        rt.click("Send");
        frame(&mut rt);
        assert!(rt.state.pending_attachment.is_none());
        assert!(rt.state.sent[&1][0].attachment.is_some());
        assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
            n.value().is_some_and(|v| v.contains("Local"))
                || n.label().is_some_and(|l| l.contains("Local"))
        }));

        // Open Attachment Viewer on the sent sample-note.txt (UTF-8 text preview).
        let view_sent = format!("view-attachment-{HISTORY}");
        rt.click(&view_sent);
        frame(&mut rt);
        assert!(rt.find("attachment-viewer").is_some());
        assert!(rt.find("viewer-text").is_some());

        // Escape closes viewer and restores focus to its opener.
        key(&mut rt, Key::Escape);
        assert!(rt.find("attachment-viewer").is_none());

        // Open procedural RGBA image preview on fixture wireframe.png.
        let view_png = format!("view-attachment-{}", HISTORY - 3);
        rt.click(&view_png);
        frame(&mut rt);
        assert!(rt.find("attachment-viewer").is_some());
        assert!(rt.find("viewer-image").is_some());
        rt.click("Close viewer");
        frame(&mut rt);
        assert!(rt.find("attachment-viewer").is_none());
    }

    #[test]
    fn sidebar_folders_sort_new_chat_mute_archive_and_width() {
        assert_eq!(monogram("Chat 42"), "C4");
        assert_eq!(monogram("Alice Bob"), "AB");
        assert_eq!(monogram("!!!"), "#");

        let mut rt = demo(false, (1000.0, 700.0), false);
        assert!(rt.find("monogram").is_some());

        // Create a draft on chat 0 so Drafts folder and "Draft:" preview appear.
        rt.click("draft-0");
        key(&mut rt, Key::Text("Unsent preview".into()));
        rt.click("Filter drafts");
        frame(&mut rt);
        assert!(rt.find("chat-0").is_some());
        assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
            n.value()
                .is_some_and(|v| v.contains("Draft: Unsent preview"))
                || n.label()
                    .is_some_and(|l| l.contains("Draft: Unsent preview"))
        }));

        // Reset filters returns to All.
        rt.click("Reset filters");
        frame(&mut rt);
        assert_eq!(rt.state.folder, Folder::All);

        // Mute and Archive chat 0; archived chat is hidden from All and appears in Archived.
        rt.click("Mute chat");
        frame(&mut rt);
        assert!(rt.state.muted.contains(&0));
        rt.click("Archive chat");
        frame(&mut rt);
        assert!(rt.state.archived.contains(&0));
        assert!(rt.find("chat-0").is_none());

        rt.click("Filter archived");
        frame(&mut rt);
        assert!(rt.find("chat-0").is_some());
        assert!(rt.find("archived-indicator").is_some());
        rt.click("Archive chat");
        frame(&mut rt);
        assert!(rt.find("no-matching-chats").is_some());
        rt.click("Filter all");
        frame(&mut rt);

        // Sort chats cycles Recent -> Unread first -> Name A-Z keeping pinned on top.
        rt.update(|s, _| {
            s.pinned.insert(5);
        });
        frame(&mut rt);
        rt.click("Sort chats");
        frame(&mut rt);
        assert_eq!(rt.state.sort_order, SortOrder::UnreadFirst);
        assert_eq!(FilteredChats::from_state(&rt.state).get(0), Some(5));
        rt.click("Sort chats");
        frame(&mut rt);
        assert_eq!(rt.state.sort_order, SortOrder::NameAsc);
        assert_eq!(FilteredChats::from_state(&rt.state).get(0), Some(5));

        // New local chat inline creation + Escape cancel.
        rt.click("New chat");
        frame(&mut rt);
        assert!(rt.find("new-chat-name").is_some());
        key(&mut rt, Key::Escape);
        assert!(!rt.state.new_chat_open);

        rt.click("New chat");
        frame(&mut rt);
        key(&mut rt, Key::Text("Weekend notes".into()));
        key(&mut rt, Key::Enter);
        assert!(!rt.state.new_chat_open);
        assert_eq!(rt.state.custom_chats.len(), 1);
        assert_eq!(rt.state.selected, Some(CHAT_COUNT));

        // Mark all read clears unread count and announces status.
        assert!(total_unread_count(&rt.state) > 0);
        rt.click("Mark all read");
        frame(&mut rt);
        assert_eq!(total_unread_count(&rt.state), 0);
        assert!(rt.find("sidebar-status").is_some());

        // Sidebar width setting updates width and resets with Reset to defaults.
        rt.click("Settings");
        frame(&mut rt);
        rt.click("settings-width-Wide");
        frame(&mut rt);
        assert_eq!(rt.state.sidebar_width, SidebarWidth::Wide);
        assert_eq!(rt.state.sidebar_width.width(), 340.0);
        rt.click("Reset to defaults");
        frame(&mut rt);
        assert_eq!(rt.state.sidebar_width, SidebarWidth::Standard);
        assert_eq!(rt.state.sidebar_width.width(), 280.0);
    }

    #[test]
    fn text_selection_and_viewer_copy_text() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        // Click still toggles contextual actions on a bubble with selectable text.
        let bubble_key = format!("bubble-{}", HISTORY - 1);
        rt.click(&bubble_key);
        frame(&mut rt);
        assert_eq!(rt.state.selected_message, Some(HISTORY - 1));
        assert!(rt.find(&format!("reply-{}", HISTORY - 1)).is_some());

        // Cmd+C does not crash or clear the bubble selection.
        rt.key(cmd_key("c"));
        frame(&mut rt);
        assert_eq!(rt.state.selected_message, Some(HISTORY - 1));

        // Open text attachment viewer and click Copy text.
        let view_txt = format!("view-attachment-{}", HISTORY - 10);
        rt.click("chat-1");
        frame(&mut rt);
        rt.click("Attach");
        frame(&mut rt);
        rt.click("Send");
        frame(&mut rt);
        let view_sent = format!("view-attachment-{HISTORY}");
        rt.click(&view_sent);
        frame(&mut rt);
        assert!(rt.find("Copy attachment text").is_some());
        rt.click("Copy attachment text");
        frame(&mut rt);
        assert!(rt.state.viewer_copied);
        assert!(rt.find("viewer-copied-status").is_some());

        // Close resets viewer_copied.
        rt.click("Close viewer");
        frame(&mut rt);
        assert!(!rt.state.viewer_copied);
        let _ = view_txt;
    }

    #[test]
    fn diagnostics_panel_opens_refreshes_and_closes_on_escape() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        assert!(rt.find("diagnostics").is_none());

        // Feed synthetic samples and system info (no subprocesses in tests).
        rt.update(|s, _| {
            s.diagnostics.record_sample(diagnostics::Sample {
                cpu_pct: 4.5,
                rss_kib: 48 * 1024,
                footprint_bytes: Some(54 * 1024 * 1024),
            });
            s.diagnostics.record_sample(diagnostics::Sample {
                cpu_pct: 12.0,
                rss_kib: 52 * 1024,
                footprint_bytes: Some(58 * 1024 * 1024),
            });
            s.diagnostics.set_system_info(diagnostics::SystemInfo {
                cores: 8,
                total_ram_bytes: Some(16 * 1024 * 1024 * 1024),
                disk_used_bytes: Some(120 * 1024 * 1024 * 1024),
                disk_total_bytes: Some(512 * 1024 * 1024 * 1024),
            });
        });

        // Open via Diagnostics button in sidebar footer.
        rt.click("Diagnostics");
        frame(&mut rt);
        assert!(rt.state.diagnostics_open);
        assert!(rt.find("diagnostics").is_some());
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

        // Toggle Pause / Resume live updates.
        assert!(!rt.state.diagnostics_paused);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Live (2s)"))
        );
        rt.click("Toggle diagnostics live");
        frame(&mut rt);
        assert!(rt.state.diagnostics_paused);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Paused"))
        );

        // Refresh button still works while paused.
        rt.click("Refresh diagnostics");
        frame(&mut rt);
        assert!(rt.find("diagnostics-status").is_some());

        rt.click("Toggle diagnostics live");
        frame(&mut rt);
        assert!(!rt.state.diagnostics_paused);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Live (2s)"))
        );

        // Escape closes and restores focus to Diagnostics button.
        key(&mut rt, Key::Escape);
        assert!(!rt.state.diagnostics_open);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(id, node)| {
            *id == tree.focus && node.label() == Some("Resources and Diagnostics")
        }));

        // Cmd+Shift+D toggles Diagnostics open and closed, including on narrow viewport.
        rt.set_viewport((480.0, 640.0), 2.0);
        frame(&mut rt);
        let mut toggle = cmd_key("d");
        toggle.mods.shift = true;
        rt.update(|s, tx| {
            assert!(s.on_key(&toggle, tx));
        });
        frame(&mut rt);
        assert!(rt.state.diagnostics_open);
        assert!(rt.find("diagnostics").is_some());
        rt.update(|s, tx| {
            assert!(s.on_key(&toggle, tx));
        });
        frame(&mut rt);
        assert!(!rt.state.diagnostics_open);
    }

    #[test]
    fn sidebar_rail_shortcuts_and_2line_rows() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        assert!(rt.find("folder-rail").is_some());
        assert!(rt.find("sidebar-header").is_some());
        assert!(rt.find("chat-list-column").is_some());

        // Cmd+1..5 switches between all 5 folders.
        for (digit, expected) in [
            ("2", Folder::Unread),
            ("3", Folder::Pinned),
            ("4", Folder::Drafts),
            ("5", Folder::Archived),
            ("1", Folder::All),
        ] {
            rt.update(|s, tx| {
                assert!(s.on_key(&cmd_key(digit), tx));
            });
            frame(&mut rt);
            assert_eq!(rt.state.folder, expected);
        }

        // Alt+Down / Alt+Up switches to next / previous chat.
        let mut alt_down = KeyEvent::from(Key::Down);
        alt_down.mods.alt = true;
        let mut alt_up = KeyEvent::from(Key::Up);
        alt_up.mods.alt = true;
        rt.update(|s, tx| {
            assert!(s.on_key(&alt_down, tx));
        });
        frame(&mut rt);
        assert_eq!(rt.state.selected, Some(1));
        rt.update(|s, tx| {
            assert!(s.on_key(&alt_up, tx));
        });
        frame(&mut rt);
        assert_eq!(rt.state.selected, Some(0));

        // Narrow layout keeps rail visible when viewing list.
        rt.set_viewport((480.0, 640.0), 2.0);
        frame(&mut rt);
        rt.click("Chats");
        frame(&mut rt);
        assert!(rt.find("folder-rail").is_some());
        assert!(rt.find("chat-list-column").is_some());
    }

    #[test]
    fn rich_formatting_link_confirm_and_edit_delete() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        // Verify rich fixture blocks (URL + inline code at HISTORY - 1, fenced block at HISTORY - 2).
        let (body_url, _) = message_body_and_quote(&rt.state, 0, HISTORY - 1);
        assert!(body_url.contains("https://example.invalid/docs"));
        assert!(body_url.contains("`cargo test --offline`"));
        let (body_code, _) = message_body_and_quote(&rt.state, 0, HISTORY - 2);
        assert!(matches!(
            parse_rich_blocks(&body_code).as_slice(),
            [
                RichBlock::Text(_),
                RichBlock::CodeBlock(_),
                RichBlock::Text(_)
            ]
        ));

        // Verify rich message bubbles (URL + inline code and code block) stay within bubble bounds.
        for idx in [HISTORY - 1, HISTORY - 2] {
            let (bubble, _) = rt
                .presented(&format!("bubble-{idx}"))
                .unwrap_or_else(|| panic!("missing bubble-{idx}"));
            let (body, _) = rt
                .presented(&format!("bubble-{idx}/body"))
                .unwrap_or_else(|| panic!("missing body for bubble-{idx}"));
            assert!(
                bubble[2] <= MAX_BUBBLE_WIDTH + 0.5,
                "bubble-{idx} width {} exceeded {MAX_BUBBLE_WIDTH}",
                bubble[2]
            );
            assert!(
                body[0] + body[2] <= bubble[0] + bubble[2] + 0.5,
                "bubble-{idx} body right edge {} exceeded bubble right edge {}",
                body[0] + body[2],
                bubble[0] + bubble[2]
            );
        }

        // Open external link confirmation and cancel via Escape.
        rt.click(&format!("link-{}-0-1", HISTORY - 1));
        frame(&mut rt);
        assert_eq!(
            rt.state.confirm_link.as_deref(),
            Some("https://example.invalid/docs")
        );
        assert!(rt.find("confirm-link").is_some());
        key(&mut rt, Key::Escape);
        assert!(rt.state.confirm_link.is_none());

        // Send a local message, edit it in place, then delete via inline confirm.
        rt.click("draft-0");
        key(&mut rt, Key::Text("Initial text".into()));
        key(&mut rt, Key::Enter);
        let sent_idx = HISTORY;
        rt.click(&format!("bubble-{sent_idx}"));
        frame(&mut rt);
        rt.click(&format!("edit-{sent_idx}"));
        frame(&mut rt);
        assert_eq!(rt.state.editing_message, Some(sent_idx));
        assert!(rt.find("editing-banner").is_some());
        rt.update(|s, _| s.draft.text = "Edited text".into());
        key(&mut rt, Key::Enter);
        assert!(rt.state.editing_message.is_none());
        assert_eq!(rt.state.sent[&0][0].text, "Edited text");

        rt.click(&format!("bubble-{sent_idx}"));
        frame(&mut rt);
        rt.click(&format!("delete-{sent_idx}"));
        frame(&mut rt);
        assert_eq!(rt.state.confirm_delete, Some(sent_idx));
        rt.click(&format!("confirm-delete-{sent_idx}"));
        frame(&mut rt);
        assert!(rt.state.deleted_messages.contains(&(0, sent_idx)));
    }

    #[test]
    fn info_panel_jump_latest_drop_file_and_o1_unread() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        // O(1) inclusion-exclusion unread count must match brute force exactly.
        let check_unread = |s: &State| {
            let expected = (0..CHAT_COUNT)
                .filter(|&c| !s.archived.contains(&c) && s.message_count_unread(c) > 0)
                .count();
            assert_eq!(total_unread_count(s), expected);
        };
        check_unread(&rt.state);
        rt.update(|s, _| {
            s.read_chats.insert(1);
            s.read_chats.insert(5);
            s.archived.insert(1);
            s.archived.insert(3);
        });
        check_unread(&rt.state);

        // Jump to latest bar appears when viewing older history.
        assert!(rt.find("jump-to-latest-bar").is_none());
        rt.click("Older");
        frame(&mut rt);
        assert!(rt.find("jump-to-latest-bar").is_some());
        rt.click("Jump to latest");
        frame(&mut rt);
        assert_eq!(rt.state.page, 0);
        assert!(rt.find("jump-to-latest-bar").is_none());

        // Chat Info panel drawer opens, lists shared files, and opens Viewer.
        rt.click("Info");
        frame(&mut rt);
        assert!(rt.find("info-panel").is_some());
        let info_view_png = format!("info-view-{}", HISTORY - 3);
        assert!(rt.find(&info_view_png).is_some());
        rt.click(&info_view_png);
        frame(&mut rt);
        assert!(rt.find("attachment-viewer").is_some());
        assert!(rt.find("viewer-image").is_some());
        rt.click("Close viewer");
        frame(&mut rt);
        rt.click("Close info");
        frame(&mut rt);
        assert!(rt.find("info-panel").is_none());

        // Drag-and-drop safe temp file populates pending_attachment without auto-sending.
        let tmp_dir =
            std::env::temp_dir().join(format!("telerush-drop-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let tmp_file = tmp_dir.join("dropped.txt");
        std::fs::write(&tmp_file, "Dropped sample text").unwrap();
        let file_clone = std::fs::canonicalize(&tmp_file).unwrap();
        rt.update(move |s, tx| s.on_drop_files(&[file_clone], tx));
        frame(&mut rt);
        assert!(rt.state.pending_attachment.is_some());
        assert_eq!(
            rt.state.pending_attachment.as_ref().unwrap().file_name,
            "dropped.txt"
        );
        assert!(rt.find("pending-attachment-banner").is_some());
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn demo_community_topics_and_readonly_channel() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        rt.update(|s, tx| s.select_chat(Some(DEMO_COMMUNITY_CHAT), tx));
        frame(&mut rt);
        assert!(rt.find("topics-list").is_some());
        assert!(rt.find("demo-topic-1").is_some());

        // Open General topic, enter draft, switch back via Escape.
        rt.click("demo-topic-1");
        frame(&mut rt);
        assert!(rt.find("topic-header").is_some());
        rt.update(|s, _| s.draft.text = "Community draft".into());
        key(&mut rt, Key::Escape);
        assert!(rt.find("topics-list").is_some());
        assert_eq!(rt.state.demo_topic_drafts[&1].text, "Community draft");

        // Closed topic shows read-only notice.
        rt.click("demo-topic-3");
        frame(&mut rt);
        assert!(rt.find("read-only").is_some());

        // Channel shows read-only banner.
        rt.update(|s, tx| s.select_chat(Some(DEMO_CHANNEL_CHAT), tx));
        frame(&mut rt);
        assert!(rt.find("read-only").is_some());
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn sidebar_chat_right_click_context_menu() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        let (x, y) = rt.find("chat-1").expect("missing chat-1");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some(), "menu did not open at ({x}, {y})");
        rt.resolve_popup(Some("pin")).unwrap();
        frame(&mut rt);
        assert!(rt.state.pinned.contains(&1));

        rt.settle_all();
        frame(&mut rt);
        let (x, y) = rt.find("chat-1").expect("missing chat-1 after pin");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(
            rt.popup_menu().is_some(),
            "menu did not open for mute at ({x}, {y})"
        );
        rt.resolve_popup(Some("mute")).unwrap();
        frame(&mut rt);
        assert!(rt.state.muted.contains(&1));

        rt.settle_all();
        frame(&mut rt);
        let (x, y) = rt.find("chat-1").expect("missing chat-1 after mute");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some(), "menu did not open for info");
        rt.resolve_popup(Some("info")).unwrap();
        frame(&mut rt);
        assert!(rt.state.info_open);
        assert_eq!(rt.state.selected, Some(1));

        rt.settle_all();
        frame(&mut rt);
        let (x, y) = rt.find("chat-1").expect("missing chat-1 after info");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some(), "menu did not open for archive");
        rt.resolve_popup(Some("archive")).unwrap();
        frame(&mut rt);
        assert!(rt.state.archived.contains(&1));
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn bubble_right_click_context_menu() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        let bubble_key = format!("bubble-{}", HISTORY - 1);
        let (x, y) = rt.find(&bubble_key).expect("missing latest bubble");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        assert!(rt.popup_menu().is_some());
        rt.resolve_popup(Some("reply")).unwrap();
        frame(&mut rt);
        assert!(rt.state.reply_to.is_some());
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }

    #[test]
    fn forward_message_picker_dispatches_and_closes() {
        let mut rt = demo(false, (1000.0, 700.0), false);
        let bubble_key = format!("bubble-{}", HISTORY - 1);
        let (x, y) = rt.find(&bubble_key).expect("missing latest bubble");
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frame(&mut rt);
        rt.resolve_popup(Some("forward")).unwrap();
        frame(&mut rt);
        assert!(rt.find("forward-picker").is_some());
        rt.click("forward-to-1");
        frame(&mut rt);
        assert!(rt.find("forward-picker").is_none());
        assert!(rt.state.sent[&1][0].text.starts_with("Forwarded: "));
    }
}
