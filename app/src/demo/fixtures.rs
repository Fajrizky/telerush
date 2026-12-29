use rune::Pixels;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use telerush_fixtures::{MAX_WINDOW, MESSAGES_PER_CHAT as HISTORY};

// Darwin <sys/fcntl.h>: reject symlinks in any path component at open time.
#[cfg(target_os = "macos")]
pub(in crate::demo) const O_NOFOLLOW_ANY: i32 = 0x20000000;
#[cfg(all(unix, not(target_os = "macos")))]
pub(in crate::demo) const O_NOFOLLOW_ANY: i32 = 0x20000;
pub(in crate::demo) const MAX_DROP_BYTES: u64 = 20 * 1024 * 1024;
pub(in crate::demo) const INFO_DRAWER_BREAKPOINT: f32 = 960.0;

pub(in crate::demo) const DEMO_NOTICE: &str = "Local demo. Messages disappear when you quit.";
pub(in crate::demo) const EMPTY_SELECTION: &str = "Choose a chat to read its messages.";
pub(in crate::demo) const EMPTY_CHAT: &str = "No messages yet. Write the first message below.";
pub(in crate::demo) const NARROW_BREAKPOINT: f32 = 720.0;
pub(in crate::demo) const COMPOSER_STACK_WIDTH: f32 = 520.0;
pub(in crate::demo) const MAX_BUBBLE_WIDTH: f32 = 560.0;
pub(in crate::demo) const MAX_MESSAGE_CHARS: usize = 4_096;
pub(in crate::demo) const CHAR_COUNTER_THRESHOLD: usize = 3_500;
pub(in crate::demo) const TOO_LONG_ERROR: &str =
    "Shorten the message to 4,096 characters or fewer.";
pub(in crate::demo) const MAX_PREVIEW_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::demo) struct DemoAttachment {
    pub(in crate::demo) file_name: String,
    pub(in crate::demo) mime_type: String,
    pub(in crate::demo) size: usize,
    pub(in crate::demo) dimensions: Option<(u32, u32)>,
    pub(in crate::demo) text_preview: Option<String>,
}

pub(in crate::demo) fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[Preview truncated at 16 KiB]", &s[..end])
}

pub(in crate::demo) fn fixture_attachment(chat: usize, index: usize) -> Option<DemoAttachment> {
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

pub(in crate::demo) fn msg_day_offset(index: usize) -> i64 {
    if index >= HISTORY || index >= HISTORY - 4 {
        0
    } else if index >= HISTORY - 16 {
        -1
    } else {
        -2 - (((HISTORY - 16 - index) / 64) as i64)
    }
}

pub(in crate::demo) fn format_demo_date(day_offset: i64) -> String {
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

pub(in crate::demo) fn msg_time(index: usize) -> String {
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

pub(in crate::demo) fn demo_initial_unread(chat: usize) -> usize {
    if chat > 0 && (chat % 4 == 1 || chat % 7 == 3) {
        (chat % 5) + 1
    } else {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::demo) struct ReplyQuote {
    pub(in crate::demo) sender: String,
    pub(in crate::demo) snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::demo) struct SentMessage {
    pub(in crate::demo) text: String,
    pub(in crate::demo) reply_to: Option<ReplyQuote>,
    pub(in crate::demo) attachment: Option<DemoAttachment>,
}

pub(in crate::demo) fn make_snippet(body: &str) -> String {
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

pub(in crate::demo) fn procedural_wireframe_pixels(dark: bool) -> Pixels {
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

pub(in crate::demo) fn read_dropped_file(
    path: &std::path::Path,
) -> Result<DemoAttachment, &'static str> {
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

pub(in crate::demo) const DEMO_COMMUNITY_CHAT: usize = 3;
pub(in crate::demo) const DEMO_CHANNEL_CHAT: usize = 4;

pub(in crate::demo) struct DemoTopic {
    pub(in crate::demo) id: usize,
    pub(in crate::demo) name: &'static str,
    pub(in crate::demo) preview: &'static str,
    pub(in crate::demo) unread: u32,
    pub(in crate::demo) is_general: bool,
    pub(in crate::demo) closed: bool,
}

pub(in crate::demo) const DEMO_TOPICS: [DemoTopic; 3] = [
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

pub(in crate::demo) fn demo_topic_key(topic_id: usize) -> String {
    format!("demo-topic-{topic_id}")
}

pub(in crate::demo) fn demo_chat_kind_label(chat: usize) -> Option<&'static str> {
    match chat {
        DEMO_COMMUNITY_CHAT => Some("Community"),
        DEMO_CHANNEL_CHAT => Some("Channel"),
        _ => None,
    }
}

pub(in crate::demo) fn demo_is_community(chat: usize) -> bool {
    chat == DEMO_COMMUNITY_CHAT
}

pub(in crate::demo) fn demo_is_channel(chat: usize) -> bool {
    chat == DEMO_CHANNEL_CHAT
}

pub(in crate::demo) fn chat_key(chat: usize) -> String {
    format!("chat-{chat}")
}

pub(in crate::demo) fn timeline_key(chat: usize) -> String {
    format!("history-{chat}")
}

pub(in crate::demo) fn field_key(chat: usize) -> String {
    format!("draft-{chat}")
}

pub(in crate::demo) fn is_outgoing(index: usize) -> bool {
    index >= HISTORY || index % 3 == 1
}
