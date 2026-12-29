use std::path::PathBuf;
use std::sync::Arc;

mod engine;
mod media;
mod notifications;

pub(crate) use engine::Engine;

pub enum Request {
    MoreChats,
    Open(i64),
    Close,
    Older(i64),
    Latest(i64),
    Send {
        chat: i64,
        text: String,
    },
    Edit {
        chat: i64,
        message: i64,
        text: String,
    },
    Delete {
        chat: i64,
        message: i64,
    },
    Typing(i64),
    Read {
        chat: i64,
        ids: Vec<i64>,
    },
    Attach {
        chat: i64,
        path: PathBuf,
        photo: bool,
    },
    Download {
        chat: i64,
        message: i64,
    },
    Notifications(bool),
}

#[derive(Default, Clone)]
pub struct Snapshot {
    pub chats: Vec<Chat>,
    pub active: Option<i64>,
    pub messages: Vec<Message>,
    pub loading_chats: bool,
    pub loading_history: bool,
    pub more_chats: bool,
    pub more_history: bool,
    pub detached: bool,
    pub notifications: bool,
    pub notice: Option<&'static str>,
}

#[derive(Default, Clone)]
pub struct Chat {
    pub id: i64,
    pub title: Arc<str>,
    pub preview: Arc<str>,
    pub unread: u32,
    pub last_date: i64,
    pub muted: bool,
    pub last_outgoing: bool,
    pub last_read: bool,
    pub can_send: bool,
    pub can_photo: bool,
    pub can_document: bool,
    pub typing: bool,
}

#[derive(Default, Clone)]
pub struct Message {
    pub id: i64,
    pub sender: Arc<str>,
    pub text: Arc<str>,
    pub date: i64,
    pub edited: bool,
    pub read: bool,
    pub outgoing: bool,
    pub pending: bool,
    pub failed: bool,
    pub attachment: Option<Attachment>,
}

#[derive(Clone)]
pub struct Attachment {
    pub label: Arc<str>,
    pub file_name: Option<Arc<str>>,
    pub mime_type: Option<Arc<str>>,
    pub dimensions: Option<(u32, u32)>,
    pub file_id: i32,
    pub size: u64,
    pub status: Transfer,
    pub saved_path: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Available,
    Downloading,
    Saved,
    Unavailable,
}

pub enum Preview {
    Text { content: String, truncated: bool },
    Binary,
    Unreadable,
}

pub use media::{is_safe_download_path, read_text_preview};
