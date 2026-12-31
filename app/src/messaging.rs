use std::path::PathBuf;
use std::sync::Arc;

mod engine;
mod media;
mod notifications;

pub(crate) use engine::Engine;

pub enum Request {
    MoreChats,
    LoadArchive,
    SetArchived {
        chat: i64,
        archived: bool,
    },
    SaveDraft {
        chat: i64,
        thread_id: i64,
        text: String,
    },
    OpenSavedMessages,
    Open(i64),
    OpenTopic {
        chat: i64,
        thread_id: i64,
    },
    CloseTopic(i64),
    OpenAllMessages(i64),
    MoreTopics(i64),
    RefreshTopics(i64),
    SearchTopics {
        chat: i64,
        query: String,
    },
    CreateTopic {
        chat: i64,
        name: String,
    },
    ToggleTopicPinned {
        chat: i64,
        thread_id: i64,
        pinned: bool,
    },
    ToggleTopicClosed {
        chat: i64,
        thread_id: i64,
        closed: bool,
    },
    SetPinned {
        chat: i64,
        pinned: bool,
    },
    SetMuted {
        chat: i64,
        muted: bool,
    },
    SetUnread {
        chat: i64,
        unread: bool,
    },
    Close,
    Older(i64),
    Latest(i64),
    JumpToMessage {
        chat: i64,
        message_id: i64,
    },
    Send {
        chat: i64,
        text: String,
    },
    Reply {
        chat: i64,
        reply_to: i64,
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
    Resend {
        chat: i64,
        message: i64,
    },
    Forward {
        from_chat: i64,
        message_id: i64,
        to_chat: i64,
    },
    ToggleReaction {
        chat: i64,
        message_id: i64,
        emoji: String,
        add: bool,
    },
    VotePoll {
        chat: i64,
        message_id: i64,
        option_ids: Vec<i32>,
    },
    PinMessage {
        chat: i64,
        message_id: i64,
        pin: bool,
    },
    GlobalSearch(String),
    ClearGlobalSearch,
    SearchContacts(String),
    ClearContactSearch,
    OpenUser(i64),
    JoinChat(i64),
    LeaveChat(i64),
    Typing(i64),
    Read {
        chat: i64,
        ids: Vec<i64>,
    },
    Attach {
        chat: i64,
        path: PathBuf,
        photo: bool,
        caption: String,
    },
    Download {
        chat: i64,
        message: i64,
    },
    Notifications(bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatKind {
    #[default]
    Private,
    Group,
    Forum,
    Channel,
}

impl ChatKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Private => "Direct",
            Self::Group => "Group",
            Self::Forum => "Community",
            Self::Channel => "Channel",
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ForumTopic {
    pub thread_id: i64,
    pub name: Arc<str>,
    pub unread: u32,
    pub pinned: bool,
    pub closed: bool,
    pub is_general: bool,
    pub preview: Arc<str>,
    pub last_date: i64,
    pub last_message_id: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PinnedMessage {
    pub message_id: i64,
    pub sender: Arc<str>,
    pub snippet: Arc<str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchHit {
    pub chat_id: i64,
    pub chat_title: Arc<str>,
    pub message_id: i64,
    pub sender: Arc<str>,
    pub snippet: Arc<str>,
    pub date: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactHit {
    pub chat_id: i64,
    pub user_id: i64,
    pub title: Arc<str>,
    pub username: Arc<str>,
    pub is_channel: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConnectionState {
    #[default]
    Ready,
    Connecting,
    Updating,
    WaitingForNetwork,
}

impl ConnectionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Connected",
            Self::Connecting => "Connecting…",
            Self::Updating => "Updating…",
            Self::WaitingForNetwork => "Waiting for network…",
        }
    }
}

#[derive(Default, Clone)]
pub struct Snapshot {
    pub connection: ConnectionState,
    pub chats: Vec<Chat>,
    pub active: Option<i64>,
    pub active_topic: Option<i64>,
    pub viewing_all_messages: bool,
    pub topics: Vec<ForumTopic>,
    pub loading_topics: bool,
    pub more_topics: bool,
    pub pinned_message: Option<PinnedMessage>,
    pub jump_target: Option<i64>,
    pub global_search_results: Vec<SearchHit>,
    pub searching_global: bool,
    pub contact_results: Vec<ContactHit>,
    pub searching_contacts: bool,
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
    pub kind: ChatKind,
    pub member_count: u32,
    pub is_forum: bool,
    pub unread: u32,
    pub marked_unread: bool,
    pub pinned: bool,
    pub last_date: i64,
    pub muted: bool,
    pub last_outgoing: bool,
    pub last_read: bool,
    pub can_send: bool,
    pub can_photo: bool,
    pub can_document: bool,
    pub can_create_topics: bool,
    pub typing: bool,
    pub status: Arc<str>,
    pub online: bool,
    pub not_joined: bool,
    pub archived: bool,
    pub saved_messages: bool,
    pub server_draft: Option<Arc<str>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ReplyInfo {
    pub message_id: i64,
    pub sender: Arc<str>,
    pub snippet: Arc<str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Reaction {
    pub emoji: Arc<str>,
    pub count: u32,
    pub chosen: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EntityKind {
    Bold,
    Italic,
    Code,
    Pre,
    Spoiler,
    Url,
    TextUrl(Arc<str>),
    Mention,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextEntity {
    pub offset: usize,
    pub length: usize,
    pub kind: EntityKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RichMedia {
    Poll {
        question: Arc<str>,
        options: Vec<(Arc<str>, u32, u8)>,
        chosen_options: Vec<usize>,
        allows_multiple: bool,
        total_voters: u32,
        is_closed: bool,
    },
    Voice {
        duration_secs: u32,
    },
    Video {
        duration_secs: u32,
        is_note: bool,
    },
    Sticker {
        emoji: Arc<str>,
    },
}

#[derive(Default, Clone)]
pub struct Message {
    pub id: i64,
    pub topic_id: Option<i64>,
    pub sender: Arc<str>,
    pub text: Arc<str>,
    pub entities: Vec<TextEntity>,
    pub reply_to: Option<ReplyInfo>,
    pub reactions: Vec<Reaction>,
    pub rich_media: Option<RichMedia>,
    pub date: i64,
    pub edited: bool,
    pub read: bool,
    pub outgoing: bool,
    pub pending: bool,
    pub failed: bool,
    pub retry_allowed: bool,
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
    pub progress: Option<u8>,
    pub saved_path: Option<PathBuf>,
    pub local_path: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Available,
    Downloading,
    Failed,
    Saved,
    Unavailable,
}

pub enum Preview {
    Loading,
    Text {
        content: String,
        truncated: bool,
    },
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    Binary,
    Unreadable,
}

pub use media::{decode_bmp_rgba, is_safe_download_path, load_image_preview, read_text_preview};
