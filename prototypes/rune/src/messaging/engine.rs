use super::{
    Chat, ChatKind, ConnectionState, ContactHit, EntityKind, ForumTopic, Message, PinnedMessage,
    Reaction, ReplyInfo, Request, RichMedia, SearchHit, Snapshot, TextEntity, media,
    notifications::Alerts,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const PAGE: usize = 50;
const WINDOW: usize = 300;
const CHAT_LIMIT: usize = 4096;
const USER_LIMIT: usize = 8192;

fn kind(v: &Value) -> &str {
    v["@type"].as_str().unwrap_or_default()
}

fn number(v: &Value) -> i64 {
    // TDLib serializes int64 (not int53) as decimal strings.
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .unwrap_or_default()
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(content: &Value) -> &str {
    if kind(content) == "messageText" {
        return string(&content["text"]["text"]);
    }
    let caption = string(&content["caption"]["text"]);
    if !caption.is_empty() {
        return caption;
    }
    match kind(content) {
        "messagePhoto" => "Photo",
        "messageDocument" => "Document",
        "messageVideo" => "Video",
        "messageVideoNote" => "Video message",
        "messageVoiceNote" => "Voice message",
        "messageAudio" => "Audio",
        "messageSticker" => "Sticker",
        "messageAnimation" => "Animation",
        "messagePoll" => "Poll",
        "messageCall" => "Call",
        "messageLocation" => "Location",
        "messageContact" => "Contact",
        _ => "Unsupported message",
    }
}

fn preview(content: &Value) -> Arc<str> {
    text(content).chars().take(120).collect::<String>().into()
}

#[derive(Default, Clone, Copy)]
struct SupergroupMeta {
    is_channel: bool,
    is_forum: bool,
    member_count: u32,
}

#[derive(Default)]
struct Conversation {
    row: Chat,
    order: i64,
    archive_order: i64,
    last_id: i64,
    last_read_outbox_id: i64,
    supergroup_id: i64,
    basic_group_id: i64,
    private_user_id: i64,
    protected: bool,
    muted: Option<bool>,
    typing_since: Option<Instant>,
}

impl Conversation {
    fn is_muted(&self, muted_private: bool, muted_groups: bool, muted_channels: bool) -> bool {
        self.muted.unwrap_or(match self.row.kind {
            ChatKind::Private => muted_private,
            ChatKind::Channel => muted_channels,
            ChatKind::Group | ChatKind::Forum => muted_groups,
        })
    }
    fn permissions(&mut self, p: &Value) {
        self.row.can_send = p["can_send_basic_messages"] == true;
        self.row.can_photo = p["can_send_photos"] == true;
        self.row.can_document = p["can_send_documents"] == true;
    }

    fn settings(&mut self, s: &Value) {
        self.muted = (s["use_default_mute_for"] == false).then(|| number(&s["mute_for"]) > 0);
    }

    fn positions(&mut self, v: &Value) {
        let positions = list(&v["positions"]);
        if let Some(pos) = positions
            .iter()
            .find(|p| kind(&p["list"]) == "chatListMain")
        {
            self.order = number(&pos["order"]);
            self.row.pinned = pos["is_pinned"] == true;
        } else if !positions.is_empty() {
            self.order = 0;
            self.row.pinned = false;
        }
        if let Some(pos) = positions
            .iter()
            .find(|p| kind(&p["list"]) == "chatListArchive")
        {
            self.archive_order = number(&pos["order"]);
        } else if !positions.is_empty() {
            self.archive_order = 0;
        }
        self.row.archived = self.archive_order > 0 && self.order == 0;
    }

    fn draft(&mut self, draft_msg: &Value) {
        let draft_txt = string(&draft_msg["input_message_text"]["text"]["text"]).trim();
        self.row.server_draft = (!draft_txt.is_empty()).then(|| Arc::from(draft_txt));
    }

    fn last(&mut self, message: &Value) {
        self.last_id = number(&message["id"]);
        if self.last_id == 0 {
            self.row.preview = Arc::default();
            self.row.last_date = 0;
            self.row.last_outgoing = false;
            self.row.last_read = false;
        } else {
            self.row.preview = preview(&message["content"]);
            self.row.last_date = number(&message["date"]);
            self.row.last_outgoing = message["is_outgoing"] == true;
            self.row.last_read = self.row.last_outgoing && self.last_id <= self.last_read_outbox_id;
        }
    }
}

fn parse_user_status(status: &Value) -> (Arc<str>, bool) {
    match kind(status) {
        "userStatusOnline" => ("Online".into(), true),
        "userStatusRecently" => ("Last seen recently".into(), false),
        "userStatusLastWeek" => ("Last seen within a week".into(), false),
        "userStatusLastMonth" => ("Last seen within a month".into(), false),
        "userStatusOffline" => {
            if number(&status["was_online"]) > 0 {
                ("Last seen offline".into(), false)
            } else {
                ("Offline".into(), false)
            }
        }
        _ => (Arc::default(), false),
    }
}

fn parse_rich_media(content: &Value) -> Option<RichMedia> {
    match kind(content) {
        "messagePoll" => {
            let poll = &content["poll"];
            let question = string(&poll["question"]["text"]);
            let question = if question.is_empty() {
                string(&poll["question"])
            } else {
                question
            };
            let raw_opts = list(&poll["options"]);
            let mut chosen_options = Vec::new();
            let options = raw_opts
                .iter()
                .enumerate()
                .map(|(idx, o)| {
                    if o["is_chosen"] == true {
                        chosen_options.push(idx);
                    }
                    let txt = string(&o["text"]["text"]);
                    let txt = if txt.is_empty() {
                        string(&o["text"])
                    } else {
                        txt
                    };
                    let votes = number(&o["voter_count"]).max(0) as u32;
                    let pct = number(&o["vote_percentage"]).clamp(0, 100) as u8;
                    (txt.into(), votes, pct)
                })
                .collect();
            let allows_multiple = poll["type"]["allow_multiple_answers"] == true;
            Some(RichMedia::Poll {
                question: question.into(),
                options,
                chosen_options,
                allows_multiple,
                total_voters: number(&poll["total_voter_count"]).max(0) as u32,
                is_closed: poll["is_closed"] == true,
            })
        }
        "messageVoiceNote" => Some(RichMedia::Voice {
            duration_secs: number(&content["voice_note"]["duration"]).max(0) as u32,
        }),
        "messageVideo" => Some(RichMedia::Video {
            duration_secs: number(&content["video"]["duration"]).max(0) as u32,
            is_note: false,
        }),
        "messageVideoNote" => Some(RichMedia::Video {
            duration_secs: number(&content["video_note"]["duration"]).max(0) as u32,
            is_note: true,
        }),
        "messageSticker" => Some(RichMedia::Sticker {
            emoji: string(&content["sticker"]["emoji"]).into(),
        }),
        _ => None,
    }
}

fn utf16_to_utf8_offset(s: &str, u16_pos: usize) -> Option<usize> {
    let mut u16_acc = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_acc == u16_pos {
            return Some(byte_idx);
        }
        u16_acc += ch.len_utf16();
        if u16_acc > u16_pos {
            return None;
        }
    }
    (u16_acc == u16_pos).then_some(s.len())
}

fn formatted_text_value(content: &Value) -> &Value {
    match kind(content) {
        "messageText" => &content["text"],
        _ => &content["caption"],
    }
}

fn parse_entities(content: &Value) -> Vec<TextEntity> {
    let formatted = formatted_text_value(content);
    let body = string(&formatted["text"]);
    if body.is_empty() {
        return Vec::new();
    }
    list(&formatted["entities"])
        .iter()
        .filter_map(|e| {
            let off = usize::try_from(number(&e["offset"])).ok()?;
            let len = usize::try_from(number(&e["length"])).ok()?;
            if len == 0 {
                return None;
            }
            let start = utf16_to_utf8_offset(body, off)?;
            let end = utf16_to_utf8_offset(body, off.checked_add(len)?)?;
            if end <= start {
                return None;
            }
            let ty = &e["type"];
            let kind = match kind(ty) {
                "textEntityTypeBold" => EntityKind::Bold,
                "textEntityTypeItalic" => EntityKind::Italic,
                "textEntityTypeCode" => EntityKind::Code,
                "textEntityTypePre" | "textEntityTypePreCode" => EntityKind::Pre,
                "textEntityTypeSpoiler" => EntityKind::Spoiler,
                "textEntityTypeUrl" => EntityKind::Url,
                "textEntityTypeTextUrl" => {
                    let url = string(&ty["url"]);
                    if url.is_empty() {
                        return None;
                    }
                    EntityKind::TextUrl(url.into())
                }
                "textEntityTypeMention" => EntityKind::Mention,
                _ => return None,
            };
            Some(TextEntity {
                offset: start,
                length: end - start,
                kind,
            })
        })
        .collect()
}

pub(crate) fn build_formatted_text(input: &str) -> Value {
    let mut out = String::with_capacity(input.len());
    let mut entities: Vec<Value> = Vec::new();
    let mut rest = input;
    let mut u16_pos = 0usize;

    let push_entity = |entities: &mut Vec<Value>, ty: &str, offset: usize, len: usize| {
        if len > 0 {
            entities.push(json!({
                "@type":"textEntity",
                "offset":offset,
                "length":len,
                "type":{"@type":ty}
            }));
        }
    };

    while !rest.is_empty() {
        let matched = if let Some(after) = rest.strip_prefix("```") {
            after.find("```").map(|end| {
                let inner = &after[..end];
                ("textEntityTypePre", inner, &after[end + 3..])
            })
        } else if let Some(after) = rest.strip_prefix("**") {
            after
                .find("**")
                .filter(|&end| end > 0)
                .map(|end| ("textEntityTypeBold", &after[..end], &after[end + 2..]))
        } else if let Some(after) = rest.strip_prefix('`') {
            after
                .find('`')
                .filter(|&end| end > 0)
                .map(|end| ("textEntityTypeCode", &after[..end], &after[end + 1..]))
        } else if let Some(after) = rest.strip_prefix('*') {
            after
                .find('*')
                .filter(|&end| end > 0)
                .map(|end| ("textEntityTypeItalic", &after[..end], &after[end + 1..]))
        } else {
            None
        };
        if let Some((ty, inner, next_rest)) = matched {
            let len_u16: usize = inner.chars().map(char::len_utf16).sum();
            out.push_str(inner);
            push_entity(&mut entities, ty, u16_pos, len_u16);
            u16_pos += len_u16;
            rest = next_rest;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            u16_pos += ch.len_utf16();
            rest = &rest[ch.len_utf8()..];
        }
    }

    json!({
        "@type":"formattedText",
        "text":out,
        "entities":entities
    })
}

fn parse_reactions(interaction_info: &Value) -> Vec<Reaction> {
    list(&interaction_info["reactions"]["reactions"])
        .iter()
        .filter_map(|r| {
            if kind(&r["type"]) != "reactionTypeEmoji" {
                return None;
            }
            let emoji = string(&r["type"]["emoji"]);
            let count = number(&r["total_count"]).max(0) as u32;
            if emoji.is_empty() || count == 0 {
                return None;
            }
            Some(Reaction {
                emoji: emoji.into(),
                count,
                chosen: r["is_chosen"] == true,
            })
        })
        .collect()
}

struct Entry {
    row: Message,
    user: i64,
    sender_chat: i64,
    reply_to_id: i64,
    savable: bool,
}

impl Entry {
    fn new(v: &Value) -> Self {
        let state = kind(&v["sending_state"]);
        let reply_to_id = match number(&v["reply_to"]["message_id"]) {
            0 => number(&v["reply_to_message_id"]),
            id => id,
        };
        let savable = v["can_be_saved"] == true
            && v["self_destruct_type"].is_null()
            && v["ephemeral_content"].is_null()
            && v["is_secret"] != true
            && v["has_protected_content"] != true
            && v["self_destruct_in"].as_f64().unwrap_or_default() == 0.0;
        Self {
            row: Message {
                id: number(&v["id"]),
                date: number(&v["date"]),
                edited: number(&v["edit_date"]) > 0,
                outgoing: v["is_outgoing"] == true,
                pending: state == "messageSendingStatePending",
                failed: state == "messageSendingStateFailed",
                text: text(&v["content"]).into(),
                entities: parse_entities(&v["content"]),
                reactions: parse_reactions(&v["interaction_info"]),
                rich_media: parse_rich_media(&v["content"]),
                attachment: savable.then(|| media::attachment(v)).flatten(),
                ..Default::default()
            },
            user: number(&v["sender_id"]["user_id"]),
            sender_chat: number(&v["sender_id"]["chat_id"]),
            reply_to_id,
            savable,
        }
    }

    fn edit(&mut self, content: &Value) {
        self.row.text = text(content).into();
        self.row.entities = parse_entities(content);
        self.row.rich_media = parse_rich_media(content);
        self.row.attachment = if self.savable {
            media::attachment(&json!({"@type":"message", "can_be_saved":true, "content":content}))
        } else {
            None
        };
    }
}

struct History {
    tag: String,
    before: i64,
    jump: Option<i64>,
    // A history response can predate a deletion or edit on the update stream.
    changes: HashMap<i64, Option<Value>>,
}

#[derive(Default)]
pub(crate) struct Engine {
    chats: BTreeMap<i64, Conversation>,
    supergroups: BTreeMap<i64, SupergroupMeta>,
    basic_groups: BTreeMap<i64, u32>,
    users: BTreeMap<i64, Arc<str>>,
    user_statuses: HashMap<i64, (Arc<str>, bool)>,
    me_id: i64,
    me_req: Option<String>,
    connection: ConnectionState,
    active: Option<i64>,
    active_topic: Option<i64>,
    viewing_all_messages: bool,
    topics: BTreeMap<i64, ForumTopic>,
    topics_loading: Option<String>,
    more_topics: bool,
    topics_offset: (i64, i64, i64),
    pinned_message: Option<PinnedMessage>,
    pinned_req: Option<String>,
    jump_target: Option<i64>,
    global_search_req: Option<String>,
    global_search_results: Vec<SearchHit>,
    contact_req: Option<String>,
    pubchat_req: Option<String>,
    contact_results: Vec<ContactHit>,
    messages: BTreeMap<i64, Entry>,
    history: Option<History>,
    older: bool,
    detached: bool,
    retired: VecDeque<(i64, i64)>,
    loading: Option<String>,
    more: bool,
    next: u64,
    requests: Vec<Value>,
    typed: Option<Instant>,
    transfers: media::Transfers,
    alerts: Alerts,
    muted_groups: bool,
    muted_private: bool,
    muted_channels: bool,
    notifications: bool,
    setting: Option<String>,
    notice: Option<&'static str>,
    dirty: bool,
    published: Option<Instant>,
}

impl Engine {
    fn queue(&mut self, purpose: &str, mut v: Value) -> String {
        self.next += 1;
        let tag = format!("msg:{purpose}:{}", self.next);
        v["@extra"] = Value::String(tag.clone());
        self.requests.push(v);
        tag
    }

    pub fn take_requests(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.requests)
    }

    pub fn start(&mut self) {
        self.more = true;
        if self.me_id == 0 && self.me_req.is_none() {
            self.me_req = Some(self.queue("me", json!({"@type":"getMe"})));
        }
        self.request(Request::MoreChats);
    }

    fn warn(&mut self, notice: &'static str) {
        self.notice = Some(notice);
        self.dirty = true;
    }

    fn close(&mut self) {
        if let Some(chat) = self.active.take() {
            self.queue("close", json!({"@type":"closeChat","chat_id":chat}));
        }
        self.active_topic = None;
        self.viewing_all_messages = false;
        self.topics.clear();
        self.topics_loading = None;
        self.more_topics = false;
        self.topics_offset = (0, 0, 0);
        self.pinned_message = None;
        self.pinned_req = None;
        self.jump_target = None;
        self.messages.clear();
        self.history = None;
        self.older = false;
        self.detached = false;
        self.typed = None;
        self.dirty = true;
    }

    fn load_topics(&mut self, chat: i64, more: bool) {
        let (offset_date, offset_message_id, offset_message_thread_id) = if more {
            self.topics_offset
        } else {
            self.topics.clear();
            self.topics_offset = (0, 0, 0);
            self.more_topics = false;
            (0, 0, 0)
        };
        let tag = self.queue(
            "topics",
            json!({
                "@type":"getForumTopics",
                "chat_id":chat,
                "query":"",
                "offset_date":offset_date,
                "offset_message_id":offset_message_id,
                "offset_message_thread_id":offset_message_thread_id,
                "limit":PAGE
            }),
        );
        self.topics_loading = Some(tag);
        self.dirty = true;
    }

    fn parse_topic(raw: &Value) -> Option<ForumTopic> {
        let info = &raw["info"];
        let thread_id = number(&info["message_thread_id"]);
        if thread_id == 0 {
            return None;
        }
        let last_msg = &raw["last_message"];
        Some(ForumTopic {
            thread_id,
            name: string(&info["name"]).into(),
            unread: number(&raw["unread_count"]).max(0) as u32,
            pinned: raw["is_pinned"] == true,
            closed: info["is_closed"] == true,
            is_general: info["is_general"] == true,
            preview: if number(&last_msg["id"]) != 0 {
                preview(&last_msg["content"])
            } else {
                Arc::default()
            },
            last_date: number(&last_msg["date"]),
        })
    }

    fn load_pinned(&mut self, chat: i64) {
        let tag = self.queue(
            "pinned",
            json!({"@type":"getChatPinnedMessage","chat_id":chat}),
        );
        self.pinned_req = Some(tag);
    }

    fn load(&mut self, chat: i64, before: i64) {
        let request = if let Some(thread_id) = self.active_topic {
            json!({
                "@type":"getMessageThreadHistory",
                "chat_id":chat,
                "message_thread_id":thread_id,
                "from_message_id":before,
                "offset":0,
                "limit":PAGE
            })
        } else {
            json!({
                "@type":"getChatHistory","chat_id":chat,"from_message_id":before,
                "offset":0,"limit":PAGE,"only_local":false
            })
        };
        let tag = self.queue("history", request);
        if before == 0 {
            self.messages.clear();
            self.detached = false;
            self.older = false;
            self.jump_target = None;
        }
        self.history = Some(History {
            tag,
            before,
            jump: None,
            changes: HashMap::new(),
        });
        self.dirty = true;
    }

    fn load_jump(&mut self, chat: i64, message_id: i64) {
        let tag = self.queue(
            "jump",
            json!({
                "@type":"getChatHistory",
                "chat_id":chat,
                "from_message_id":message_id,
                "offset":-15,
                "limit":40,
                "only_local":false
            }),
        );
        self.messages.clear();
        self.detached = true;
        self.older = true;
        self.jump_target = Some(message_id);
        self.history = Some(History {
            tag,
            before: 0,
            jump: Some(message_id),
            changes: HashMap::new(),
        });
        self.dirty = true;
    }

    fn send(&mut self, chat: i64, content: Value) {
        self.send_with_reply(chat, content, None);
    }

    fn send_with_reply(&mut self, chat: i64, content: Value, reply_to: Option<i64>) {
        if let Some(tid) = self.active_topic
            && self.topics.get(&tid).is_some_and(|t| t.closed)
        {
            self.warn("This topic is closed.");
            return;
        }
        if self.detached {
            self.load(chat, 0);
        }
        let mut req = json!({
            "@type":"sendMessage","chat_id":chat,"input_message_content":content
        });
        if let Some(tid) = self.active_topic {
            req["message_thread_id"] = Value::from(tid);
        }
        if let Some(reply_id) = reply_to
            && reply_id > 0
        {
            req["reply_to"] = json!({
                "@type":"inputMessageReplyToMessage",
                "message_id":reply_id
            });
        }
        self.queue("send", req);
    }

    fn target(&self, chat: i64) -> Option<&Conversation> {
        self.chats
            .get(&chat)
            .filter(|c| self.active == Some(chat) && (c.order > 0 || c.archive_order > 0))
    }

    pub fn request(&mut self, request: Request) {
        match request {
            Request::MoreChats if self.more && self.loading.is_none() => {
                self.loading = Some(self.queue(
                    "chats",
                    json!({
                        "@type":"loadChats","chat_list":{"@type":"chatListMain"},"limit":PAGE
                    }),
                ));
                self.dirty = true;
            }
            Request::LoadArchive => {
                self.queue(
                    "archive",
                    json!({
                        "@type":"loadChats","chat_list":{"@type":"chatListArchive"},"limit":PAGE
                    }),
                );
            }
            Request::SetArchived { chat, archived } => {
                if let Some(c) = self.chats.get_mut(&chat) {
                    c.row.archived = archived;
                    if archived {
                        c.archive_order = c.archive_order.max(c.order.max(1));
                        c.order = 0;
                    } else {
                        c.order = c.order.max(c.archive_order.max(1));
                        c.archive_order = 0;
                    }
                    self.dirty = true;
                    let list_type = if archived {
                        "chatListArchive"
                    } else {
                        "chatListMain"
                    };
                    self.queue(
                        "set_archive",
                        json!({
                            "@type":"addChatToList",
                            "chat_id":chat,
                            "chat_list":{"@type":list_type}
                        }),
                    );
                }
            }
            Request::SaveDraft {
                chat,
                thread_id,
                text,
            } => {
                let trimmed = text.trim();
                let draft_message = if trimmed.is_empty() {
                    Value::Null
                } else {
                    json!({
                        "@type":"draftMessage",
                        "input_message_text":{
                            "@type":"inputMessageText",
                            "text":{"@type":"formattedText","text":trimmed,"entities":[]}
                        }
                    })
                };
                if let Some(c) = self.chats.get_mut(&chat)
                    && thread_id == 0
                {
                    c.row.server_draft = (!trimmed.is_empty()).then(|| Arc::from(trimmed));
                    self.dirty = true;
                }
                self.queue(
                    "draft",
                    json!({
                        "@type":"setChatDraftMessage",
                        "chat_id":chat,
                        "message_thread_id":thread_id,
                        "draft_message":draft_message
                    }),
                );
            }
            Request::OpenSavedMessages => {
                if let Some(id) = self
                    .chats
                    .values()
                    .find(|c| c.row.saved_messages)
                    .map(|c| c.row.id)
                {
                    self.request(Request::Open(id));
                } else if self.me_id != 0 {
                    let me_id = self.me_id;
                    self.request(Request::OpenUser(me_id));
                }
            }
            Request::Open(chat)
                if self
                    .chats
                    .get(&chat)
                    .is_some_and(|c| c.order > 0 || c.archive_order > 0)
                    && self.active != Some(chat) =>
            {
                let is_forum = self.chats.get(&chat).is_some_and(|c| c.row.is_forum);
                self.close();
                self.active = Some(chat);
                self.queue("open", json!({"@type":"openChat","chat_id":chat}));
                self.load_pinned(chat);
                if is_forum {
                    self.load_topics(chat, false);
                } else {
                    self.load(chat, 0);
                }
            }
            Request::OpenTopic { chat, thread_id } if self.active == Some(chat) => {
                self.active_topic = Some(thread_id);
                self.viewing_all_messages = false;
                self.load(chat, 0);
            }
            Request::CloseTopic(chat) if self.active == Some(chat) => {
                self.active_topic = None;
                self.viewing_all_messages = false;
                self.messages.clear();
                self.history = None;
                self.older = false;
                self.detached = false;
                self.dirty = true;
            }
            Request::OpenAllMessages(chat) if self.active == Some(chat) => {
                self.active_topic = None;
                self.viewing_all_messages = true;
                self.load(chat, 0);
            }
            Request::MoreTopics(chat)
                if self.active == Some(chat)
                    && self.more_topics
                    && self.topics_loading.is_none() =>
            {
                self.load_topics(chat, true);
            }
            Request::SetPinned { chat, pinned } => {
                if let Some(c) = self.chats.get_mut(&chat)
                    && c.order > 0
                {
                    c.row.pinned = pinned;
                    self.dirty = true;
                    self.queue(
                        "pin",
                        json!({
                            "@type":"toggleChatIsPinned",
                            "chat_list":{"@type":"chatListMain"},
                            "chat_id":chat,
                            "is_pinned":pinned
                        }),
                    );
                }
            }
            Request::SetMuted { chat, muted } => {
                if let Some(c) = self.chats.get_mut(&chat)
                    && c.order > 0
                {
                    c.muted = Some(muted);
                    self.dirty = true;
                    self.queue(
                        "mute",
                        json!({
                            "@type":"setChatNotificationSettings",
                            "chat_id":chat,
                            "notification_settings":{
                                "@type":"chatNotificationSettings",
                                "use_default_mute_for":false,
                                "mute_for":if muted { i32::MAX } else { 0 },
                                "use_default_sound":true,
                                "use_default_show_preview":true,
                                "use_default_mute_stories":true,
                                "use_default_story_sound":true,
                                "use_default_show_story_poster":true,
                                "use_default_disable_pinned_message_notifications":true,
                                "use_default_disable_mention_notifications":true
                            }
                        }),
                    );
                }
            }
            Request::SetUnread { chat, unread } => {
                if let Some(c) = self.chats.get_mut(&chat)
                    && c.order > 0
                {
                    c.row.marked_unread = unread;
                    if !unread {
                        c.row.unread = 0;
                    }
                    self.dirty = true;
                    self.queue(
                        "unread",
                        json!({
                            "@type":"toggleChatIsMarkedAsUnread",
                            "chat_id":chat,
                            "is_marked_as_unread":unread
                        }),
                    );
                }
            }
            Request::Close => self.close(),
            Request::Older(chat)
                if self.active == Some(chat) && self.older && self.history.is_none() =>
            {
                if let Some(&id) = self.messages.keys().next() {
                    self.load(chat, id);
                } else {
                    self.load(chat, 0);
                }
            }
            Request::Latest(chat) if self.active == Some(chat) => self.load(chat, 0),
            Request::JumpToMessage { chat, message_id }
                if message_id > 0
                    && self
                        .chats
                        .get(&chat)
                        .is_some_and(|c| c.order > 0 || c.archive_order > 0) =>
            {
                if self.active != Some(chat) {
                    self.close();
                    self.active = Some(chat);
                    self.queue("open", json!({"@type":"openChat","chat_id":chat}));
                    self.load_pinned(chat);
                }
                self.load_jump(chat, message_id);
            }
            Request::Send { chat, text } => {
                if !self.target(chat).is_some_and(|c| c.row.can_send) {
                    self.warn("Cannot send a message to this chat.");
                } else if text.trim().is_empty() || text.chars().count() > 4096 {
                    self.warn("Enter a message of up to 4096 characters.");
                } else {
                    self.send(
                        chat,
                        json!({
                            "@type":"inputMessageText",
                            "text":build_formatted_text(&text),
                            "clear_draft":false
                        }),
                    );
                }
            }
            Request::Reply {
                chat,
                reply_to,
                text,
            } => {
                if !self.target(chat).is_some_and(|c| c.row.can_send) {
                    self.warn("Cannot send a message to this chat.");
                } else if text.trim().is_empty() || text.chars().count() > 4096 {
                    self.warn("Enter a message of up to 4096 characters.");
                } else {
                    self.send_with_reply(
                        chat,
                        json!({
                            "@type":"inputMessageText",
                            "text":build_formatted_text(&text),
                            "clear_draft":false
                        }),
                        Some(reply_to),
                    );
                }
            }
            Request::Edit {
                chat,
                message,
                text,
            } => {
                let editable = self.target(chat).is_some_and(|c| c.row.can_send)
                    && self
                        .messages
                        .get(&message)
                        .is_some_and(|m| m.row.outgoing && !m.row.pending && !m.row.failed);
                if !editable {
                    self.warn("Cannot edit this message.");
                } else if text.trim().is_empty() || text.chars().count() > 4096 {
                    self.warn("Enter a message of up to 4096 characters.");
                } else {
                    self.queue(
                        "edit",
                        json!({
                            "@type":"editMessageText",
                            "chat_id":chat,
                            "message_id":message,
                            "input_message_content":{
                                "@type":"inputMessageText",
                                "text":build_formatted_text(&text),
                                "clear_draft":false
                            }
                        }),
                    );
                }
            }
            Request::Delete { chat, message } => {
                let deletable = self.target(chat).is_some()
                    && self
                        .messages
                        .get(&message)
                        .is_some_and(|m| m.row.outgoing && !m.row.pending && !m.row.failed);
                if !deletable {
                    self.warn("Cannot delete this message.");
                } else {
                    self.queue(
                        "delete",
                        json!({
                            "@type":"deleteMessages",
                            "chat_id":chat,
                            "message_ids":[message],
                            "revoke":true
                        }),
                    );
                }
            }
            Request::Forward {
                from_chat,
                message_id,
                to_chat,
            } => {
                let valid = self.active == Some(from_chat)
                    && self.messages.contains_key(&message_id)
                    && self
                        .chats
                        .get(&to_chat)
                        .is_some_and(|c| c.order > 0 && c.row.can_send);
                if !valid {
                    self.warn("Cannot forward message to this chat.");
                } else {
                    self.queue(
                        "forward",
                        json!({
                            "@type":"forwardMessages",
                            "chat_id":to_chat,
                            "from_chat_id":from_chat,
                            "message_ids":[message_id],
                            "send_copy":false,
                            "remove_caption":false
                        }),
                    );
                }
            }
            Request::ToggleReaction {
                chat,
                message_id,
                emoji,
                add,
            } => {
                if self.active == Some(chat)
                    && let Some(m) = self.messages.get_mut(&message_id)
                {
                    if add {
                        if let Some(r) = m
                            .row
                            .reactions
                            .iter_mut()
                            .find(|r| r.emoji.as_ref() == emoji)
                        {
                            if !r.chosen {
                                r.chosen = true;
                                r.count = r.count.saturating_add(1);
                            }
                        } else {
                            m.row.reactions.push(Reaction {
                                emoji: emoji.clone().into(),
                                count: 1,
                                chosen: true,
                            });
                        }
                        self.queue(
                            "react",
                            json!({
                                "@type":"addMessageReaction",
                                "chat_id":chat,
                                "message_id":message_id,
                                "reaction_type":{"@type":"reactionTypeEmoji","emoji":emoji},
                                "is_big":false,
                                "update_recent_reactions":false
                            }),
                        );
                    } else {
                        if let Some(pos) = m
                            .row
                            .reactions
                            .iter()
                            .position(|r| r.emoji.as_ref() == emoji)
                        {
                            let r = &mut m.row.reactions[pos];
                            if r.chosen {
                                r.chosen = false;
                                r.count = r.count.saturating_sub(1);
                            }
                            if r.count == 0 {
                                m.row.reactions.remove(pos);
                            }
                        }
                        self.queue(
                            "react",
                            json!({
                                "@type":"removeMessageReaction",
                                "chat_id":chat,
                                "message_id":message_id,
                                "reaction_type":{"@type":"reactionTypeEmoji","emoji":emoji}
                            }),
                        );
                    }
                    self.dirty = true;
                }
            }
            Request::Attach {
                chat,
                path,
                photo,
                caption,
            } => {
                if !self.target(chat).is_some_and(|c| {
                    if photo {
                        c.row.can_photo
                    } else {
                        c.row.can_document
                    }
                }) {
                    self.warn("Cannot send this attachment to this chat.");
                    return;
                }
                match media::upload(&path, photo, &caption) {
                    Ok(content) => self.send(chat, content),
                    Err(note) => self.warn(note),
                }
            }
            Request::Download { chat, message } => {
                if !self.target(chat).is_some_and(|c| !c.protected) {
                    self.warn("Download unavailable.");
                    return;
                }
                let Some(a) = self
                    .messages
                    .get_mut(&message)
                    .and_then(|m| m.row.attachment.as_mut())
                else {
                    self.warn("Download unavailable.");
                    return;
                };
                match self.transfers.download(a) {
                    Ok(v) => {
                        a.status = super::Transfer::Downloading;
                        self.requests.push(v);
                        self.dirty = true;
                    }
                    Err(note) => self.warn(note),
                }
            }
            Request::Typing(chat)
                if self.target(chat).is_some_and(|c| c.row.can_send)
                    && self
                        .typed
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(4)) =>
            {
                self.typed = Some(Instant::now());
                let mut req = json!({
                    "@type":"sendChatAction","chat_id":chat,"action":{"@type":"chatActionTyping"}
                });
                if let Some(tid) = self.active_topic {
                    req["message_thread_id"] = Value::from(tid);
                }
                self.queue("typing", req);
            }
            Request::Read { chat, ids } if self.target(chat).is_some() => {
                let mut visible = Vec::new();
                for id in ids {
                    if self
                        .messages
                        .get(&id)
                        .is_some_and(|m| !m.row.outgoing && !m.row.pending && !m.row.failed)
                        && !visible.contains(&id)
                    {
                        visible.push(id);
                    }
                }
                for chunk in visible.chunks(100) {
                    self.queue(
                        "read",
                        json!({
                            "@type":"viewMessages","chat_id":chat,"message_ids":chunk,
                            "source":{"@type":"messageSourceChatHistory"},"force_read":false
                        }),
                    );
                }
            }
            Request::VotePoll {
                chat,
                message_id,
                option_ids,
            } if self.target(chat).is_some() && message_id > 0 => {
                self.queue(
                    "vote",
                    json!({
                        "@type":"setPollAnswer",
                        "chat_id":chat,
                        "message_id":message_id,
                        "option_ids":option_ids
                    }),
                );
            }
            Request::PinMessage {
                chat,
                message_id,
                pin,
            } if self.target(chat).is_some() && message_id > 0 => {
                if pin {
                    self.queue(
                        "pin_msg",
                        json!({
                            "@type":"pinChatMessage",
                            "chat_id":chat,
                            "message_id":message_id,
                            "disable_notification":true,
                            "only_for_self":false
                        }),
                    );
                } else {
                    self.queue(
                        "unpin_msg",
                        json!({
                            "@type":"unpinChatMessage",
                            "chat_id":chat,
                            "message_id":message_id
                        }),
                    );
                }
            }
            Request::GlobalSearch(query) => {
                let trimmed = query.trim();
                if trimmed.is_empty() {
                    self.global_search_req = None;
                    self.global_search_results.clear();
                    self.dirty = true;
                } else {
                    let tag = self.queue(
                        "gsearch",
                        json!({
                            "@type":"searchMessages",
                            "chat_list":{"@type":"chatListMain"},
                            "query":trimmed,
                            "offset":"",
                            "limit":30
                        }),
                    );
                    self.global_search_req = Some(tag);
                    self.dirty = true;
                }
            }
            Request::ClearGlobalSearch => {
                self.global_search_req = None;
                self.global_search_results.clear();
                self.dirty = true;
            }
            Request::SearchContacts(query) => {
                let trimmed = query.trim();
                self.contact_results.clear();
                self.contact_req = None;
                self.pubchat_req = None;
                if !trimmed.is_empty() {
                    let tag = self.queue(
                        "contacts",
                        json!({"@type":"searchContacts","query":trimmed,"limit":20}),
                    );
                    self.contact_req = Some(tag);
                    let username = trimmed.trim_start_matches('@');
                    if username.len() >= 4
                        && username
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    {
                        let ptag = self.queue(
                            "pubchat",
                            json!({"@type":"searchPublicChat","username":username}),
                        );
                        self.pubchat_req = Some(ptag);
                    }
                }
                self.dirty = true;
            }
            Request::ClearContactSearch => {
                self.contact_req = None;
                self.pubchat_req = None;
                self.contact_results.clear();
                self.dirty = true;
            }
            Request::OpenUser(user_id) if user_id != 0 => {
                self.queue(
                    "openuser",
                    json!({"@type":"createPrivateChat","user_id":user_id,"force":false}),
                );
            }
            Request::JoinChat(chat) if self.chats.contains_key(&chat) => {
                if let Some(c) = self.chats.get_mut(&chat) {
                    c.row.not_joined = false;
                    if c.order == 0 {
                        c.order = 1;
                    }
                }
                self.queue("join", json!({"@type":"joinChat","chat_id":chat}));
                self.dirty = true;
            }
            Request::LeaveChat(chat) if self.chats.contains_key(&chat) => {
                if let Some(c) = self.chats.get_mut(&chat) {
                    c.row.not_joined = true;
                }
                if self.active == Some(chat) {
                    self.close();
                }
                self.queue("leave", json!({"@type":"leaveChat","chat_id":chat}));
                self.dirty = true;
            }
            Request::Notifications(enabled) => {
                if let Err(note) = self.alerts.set_enabled(enabled) {
                    self.warn(note);
                    return;
                }
                self.notifications = enabled;
                self.setting = Some(self.queue(
                    "alerts",
                    json!({
                        "@type":"setOption","name":"notification_group_count_max",
                        "value":{"@type":"optionValueInteger","value":if enabled {5} else {0}}
                    }),
                ));
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn add_chat(&mut self, v: &Value) {
        let id = number(&v["id"]);
        if id == 0 {
            return;
        }
        let ty = &v["type"];
        let mut supergroup_id = 0;
        let mut basic_group_id = 0;
        let mut private_user_id = 0;
        let mut member_count = 0u32;
        let mut is_forum = false;
        let chat_kind = match kind(ty) {
            "chatTypePrivate" => {
                private_user_id = number(&ty["user_id"]);
                ChatKind::Private
            }
            "chatTypeBasicGroup" => {
                basic_group_id = number(&ty["basic_group_id"]);
                member_count = self.basic_groups.get(&basic_group_id).copied().unwrap_or(0);
                ChatKind::Group
            }
            "chatTypeSupergroup" => {
                supergroup_id = number(&ty["supergroup_id"]);
                let sg = self.supergroups.get(&supergroup_id).copied();
                member_count = sg.map_or(0, |m| m.member_count);
                let is_channel = ty["is_channel"] == true || sg.is_some_and(|m| m.is_channel);
                if is_channel {
                    ChatKind::Channel
                } else {
                    is_forum = v["view_as_topics"] == true || sg.is_some_and(|m| m.is_forum);
                    if is_forum {
                        ChatKind::Forum
                    } else {
                        ChatKind::Group
                    }
                }
            }
            _ => return,
        };
        let (status, online) = if private_user_id != 0 {
            self.user_statuses
                .get(&private_user_id)
                .cloned()
                .unwrap_or_default()
        } else {
            (Arc::default(), false)
        };
        let mut c = Conversation {
            row: Chat {
                id,
                title: string(&v["title"]).into(),
                kind: chat_kind,
                member_count,
                is_forum,
                unread: number(&v["unread_count"]).max(0) as u32,
                marked_unread: v["is_marked_as_unread"] == true,
                status,
                online,
                saved_messages: self.me_id != 0 && private_user_id == self.me_id,
                ..Default::default()
            },
            last_read_outbox_id: number(&v["last_read_outbox_message_id"]),
            supergroup_id,
            basic_group_id,
            private_user_id,
            protected: v["has_protected_content"] == true,
            ..Default::default()
        };
        c.permissions(&v["permissions"]);
        c.settings(&v["notification_settings"]);
        c.positions(v);
        c.draft(&v["draft_message"]);
        c.last(&v["last_message"]);
        self.chats.insert(id, c);
        if self.chats.len() > CHAT_LIMIT {
            let victim = self
                .chats
                .values()
                .filter(|c| Some(c.row.id) != self.active)
                .min_by_key(|c| (c.order, c.row.id))
                .map(|c| c.row.id);
            if let Some(id) = victim {
                self.chats.remove(&id);
            }
            self.more = false;
            self.warn("Chat limit reached. Only recent chats are shown.");
        }
        self.dirty = true;
    }

    fn chat_update(&mut self, v: &Value) {
        let id = number(&v["chat_id"]);
        let Some(c) = self.chats.get_mut(&id) else {
            return;
        };
        match kind(v) {
            "updateChatTitle" => c.row.title = string(&v["title"]).into(),
            "updateChatPermissions" => c.permissions(&v["permissions"]),
            "updateChatHasProtectedContent" => c.protected = v["has_protected_content"] == true,
            "updateChatNotificationSettings" => c.settings(&v["notification_settings"]),
            "updateChatReadInbox" => c.row.unread = number(&v["unread_count"]).max(0) as u32,
            "updateChatIsMarkedAsUnread" => {
                c.row.marked_unread = v["is_marked_as_unread"] == true;
            }
            "updateChatReadOutbox" => {
                c.last_read_outbox_id = c
                    .last_read_outbox_id
                    .max(number(&v["last_read_outbox_message_id"]));
                c.row.last_read =
                    c.row.last_outgoing && c.last_id > 0 && c.last_id <= c.last_read_outbox_id;
            }
            "updateChatPosition" => {
                match kind(&v["position"]["list"]) {
                    "chatListMain" => {
                        c.order = number(&v["position"]["order"]);
                        c.row.pinned = v["position"]["is_pinned"] == true;
                    }
                    "chatListArchive" => {
                        c.archive_order = number(&v["position"]["order"]);
                    }
                    _ => return,
                }
                c.row.archived = c.archive_order > 0 && c.order == 0;
            }
            "updateChatRemovedFromList" => {
                match kind(&v["chat_list"]) {
                    "chatListMain" => c.order = 0,
                    "chatListArchive" => c.archive_order = 0,
                    _ => return,
                }
                c.row.archived = c.archive_order > 0 && c.order == 0;
            }
            "updateChatLastMessage" => {
                c.last(&v["last_message"]);
                c.positions(v);
            }
            "updateChatDraftMessage" => {
                c.draft(&v["draft_message"]);
                c.positions(v);
            }
            "updateChatAction" => {
                c.row.typing = kind(&v["action"]) == "chatActionTyping";
                c.typing_since = c.row.typing.then(Instant::now);
            }
            "updateChatViewAsTopics" if c.row.kind != ChatKind::Channel => {
                let is_forum = v["view_as_topics"] == true;
                c.row.is_forum = is_forum;
                c.row.kind = if is_forum {
                    ChatKind::Forum
                } else {
                    ChatKind::Group
                };
            }
            _ => return,
        }
        if c.order == 0 && c.archive_order == 0 && self.active == Some(id) {
            self.close();
        }
        self.dirty = true;
    }

    fn remember(&mut self, id: i64, content: Option<&Value>) {
        if let Some(h) = &mut self.history {
            if h.changes.len() >= WINDOW {
                self.history = None;
                self.warn("History changed. Reload the conversation.");
            } else {
                h.changes.insert(id, content.cloned());
            }
        }
    }

    fn remove(&mut self, chat: i64, id: i64) {
        if id == 0 {
            return;
        }
        if let Some(c) = self.chats.get_mut(&chat)
            && c.last_id == id
        {
            c.last(&Value::Null);
            self.dirty = true;
        }
        if self.active == Some(chat) {
            self.messages.remove(&id);
            self.remember(id, None);
            self.dirty = true;
        }
        if self.retired.len() == WINDOW {
            self.retired.pop_front();
        }
        self.retired.push_back((chat, id));
    }

    fn edit(&mut self, v: &Value) {
        let chat = number(&v["chat_id"]);
        let id = number(&v["message_id"]);
        let content = &v["new_content"];
        if let Some(c) = self.chats.get_mut(&chat)
            && c.last_id == id
        {
            c.row.preview = preview(content);
            self.dirty = true;
        }
        if self.active == Some(chat) {
            self.remember(id, Some(content));
            if let Some(m) = self.messages.get_mut(&id) {
                m.edit(content);
                self.dirty = true;
            }
        }
    }

    fn live(&mut self, v: &Value, old: i64, failed: bool) {
        let chat = number(&v["chat_id"]);
        let id = number(&v["id"]);
        if id == 0 || !v["scheduling_state"].is_null() || self.retired.contains(&(chat, id)) {
            return;
        }
        if old != 0 && old != id {
            self.remove(chat, old);
        }
        if let Some(c) = self.chats.get_mut(&chat)
            && (id > c.last_id || (id == c.last_id && old != 0))
        {
            c.last(v);
            self.dirty = true;
        }
        if self.active != Some(chat) || (self.detached && !self.messages.contains_key(&id)) {
            return;
        }
        if let Some(tid) = self.active_topic
            && number(&v["message_thread_id"]) != tid
        {
            return;
        }
        if old == 0 && self.messages.contains_key(&id) {
            return;
        }
        let mut m = Entry::new(v);
        if failed {
            m.row.pending = false;
            m.row.failed = true;
        }
        self.messages.insert(id, m);
        if self.messages.len() > WINDOW {
            self.messages.pop_first();
            self.older = true;
        }
        self.dirty = true;
    }

    fn apply_history(&mut self, v: &Value, h: History) {
        self.dirty = true;
        if kind(v) != "messages" {
            self.warn("Could not load history. Try again.");
            return;
        }
        let mut advanced = false;
        for raw in list(&v["messages"]) {
            let id = number(&raw["id"]);
            if id == 0
                || self.active != Some(number(&raw["chat_id"]))
                || (h.before != 0 && id >= h.before)
                || !raw["scheduling_state"].is_null()
                || self
                    .active_topic
                    .is_some_and(|tid| number(&raw["message_thread_id"]) != tid)
            {
                continue;
            }
            if matches!(h.changes.get(&id), Some(None)) {
                continue;
            }
            advanced = true;
            self.messages.entry(id).or_insert_with(|| {
                let mut m = Entry::new(raw);
                if let Some(Some(content)) = h.changes.get(&id) {
                    m.edit(content);
                }
                m
            });
        }
        self.older = advanced || h.jump.is_some();
        if h.jump.is_some() {
            self.detached = true;
            self.jump_target = h.jump;
        }
        while self.messages.len() > WINDOW {
            if h.before == 0 {
                self.messages.pop_first();
                self.older = true;
            } else {
                self.messages.pop_last();
                self.detached = true;
            }
        }
    }

    fn reply(&mut self, tag: &str, v: &Value) {
        if self.me_req.as_deref() == Some(tag) {
            self.me_req = None;
            if kind(v) == "user" {
                let id = number(&v["id"]);
                if id != 0 {
                    self.me_id = id;
                    for c in self.chats.values_mut() {
                        if c.private_user_id == id {
                            c.row.saved_messages = true;
                            self.dirty = true;
                        }
                    }
                }
            }
        } else if self.loading.as_deref() == Some(tag) {
            self.loading = None;
            if kind(v) == "error" {
                if number(&v["code"]) == 404 {
                    self.more = false;
                } else {
                    self.warn("Could not load more chats. Try again.");
                }
            }
            self.dirty = true;
        } else if self.contact_req.as_deref() == Some(tag) {
            self.contact_req = None;
            if kind(v) == "users" {
                for raw_id in list(&v["user_ids"]) {
                    let user_id = number(raw_id);
                    if user_id == 0 || self.contact_results.iter().any(|h| h.user_id == user_id) {
                        continue;
                    }
                    let title = self
                        .users
                        .get(&user_id)
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| format!("User {user_id}").into());
                    self.contact_results.push(ContactHit {
                        chat_id: 0,
                        user_id,
                        title,
                        username: Arc::default(),
                        is_channel: false,
                    });
                }
            }
            self.dirty = true;
        } else if self.pubchat_req.as_deref() == Some(tag) {
            self.pubchat_req = None;
            if kind(v) == "chat" {
                let chat_id = number(&v["id"]);
                if chat_id != 0 {
                    self.add_chat(v);
                    if let Some(c) = self.chats.get_mut(&chat_id)
                        && c.order == 0
                    {
                        c.order = 1;
                    }
                    let title = string(&v["title"]).into();
                    let is_channel = v["type"]["is_channel"] == true;
                    let username = string(&v["type"]["username"]).into();
                    if !self.contact_results.iter().any(|h| h.chat_id == chat_id) {
                        self.contact_results.insert(
                            0,
                            ContactHit {
                                chat_id,
                                user_id: 0,
                                title,
                                username,
                                is_channel,
                            },
                        );
                    }
                }
            }
            self.dirty = true;
        } else if tag.starts_with("msg:openuser:") {
            if kind(v) == "chat" {
                let chat_id = number(&v["id"]);
                if chat_id != 0 {
                    self.add_chat(v);
                    if let Some(c) = self.chats.get_mut(&chat_id)
                        && c.order == 0
                    {
                        c.order = 1;
                    }
                    self.request(Request::Open(chat_id));
                }
            } else if kind(v) == "error" {
                self.warn("Could not open chat with this user.");
            }
        } else if self.global_search_req.as_deref() == Some(tag) {
            self.global_search_req = None;
            self.global_search_results.clear();
            if kind(v) == "foundMessages" {
                for raw in list(&v["messages"]) {
                    let chat_id = number(&raw["chat_id"]);
                    let message_id = number(&raw["id"]);
                    if chat_id == 0 || message_id == 0 {
                        continue;
                    }
                    let chat_title = self
                        .chats
                        .get(&chat_id)
                        .map(|c| c.row.title.clone())
                        .unwrap_or_else(|| "Chat".into());
                    let user_id = number(&raw["sender_id"]["user_id"]);
                    let sender = if raw["is_outgoing"] == true {
                        "You".into()
                    } else {
                        self.users
                            .get(&user_id)
                            .filter(|s| !s.is_empty())
                            .cloned()
                            .unwrap_or_else(|| chat_title.clone())
                    };
                    let snippet: String = text(&raw["content"])
                        .replace('\n', " ")
                        .chars()
                        .take(100)
                        .collect();
                    self.global_search_results.push(SearchHit {
                        chat_id,
                        chat_title,
                        message_id,
                        sender,
                        snippet: snippet.into(),
                        date: number(&raw["date"]),
                    });
                }
            } else if kind(v) == "error" {
                self.warn("Could not search messages. Try again.");
            }
            self.dirty = true;
        } else if self.pinned_req.as_deref() == Some(tag) {
            self.pinned_req = None;
            if kind(v) == "message" && number(&v["chat_id"]) == self.active.unwrap_or(0) {
                let msg_id = number(&v["id"]);
                let snippet: String = text(&v["content"])
                    .replace('\n', " ")
                    .chars()
                    .take(80)
                    .collect();
                let sender_id = number(&v["sender_id"]["user_id"]);
                let sender = if v["is_outgoing"] == true {
                    "You".into()
                } else {
                    self.users
                        .get(&sender_id)
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| "Pinned message".into())
                };
                self.pinned_message = Some(PinnedMessage {
                    message_id: msg_id,
                    sender,
                    snippet: if snippet.is_empty() {
                        "Attachment".into()
                    } else {
                        snippet.into()
                    },
                });
            } else {
                self.pinned_message = None;
            }
            self.dirty = true;
        } else if self.topics_loading.as_deref() == Some(tag) {
            self.topics_loading = None;
            if kind(v) == "forumTopics" {
                let items = list(&v["topics"]);
                for raw in items {
                    if let Some(topic) = Self::parse_topic(raw) {
                        self.topics.insert(topic.thread_id, topic);
                    }
                }
                let next_date = number(&v["next_offset_date"]);
                let next_msg = number(&v["next_offset_message_id"]);
                let next_tid = number(&v["next_offset_message_thread_id"]);
                self.topics_offset = (next_date, next_msg, next_tid);
                self.more_topics =
                    !items.is_empty() && (next_date != 0 || next_msg != 0 || next_tid != 0);
            } else if kind(v) == "error" {
                self.more_topics = false;
                self.warn("Could not load topics. Try again.");
            }
            self.dirty = true;
        } else if self.history.as_ref().is_some_and(|h| h.tag == tag) {
            if let Some(h) = self.history.take() {
                self.apply_history(v, h);
            }
        } else if tag.starts_with("msg:send:") {
            match kind(v) {
                "message" => self.live(v, 0, false),
                "error" => self.warn("Message not sent. Check chat permissions and try again."),
                _ => {}
            }
        } else if self.setting.as_deref() == Some(tag) {
            self.setting = None;
            if kind(v) == "error" {
                self.notifications = false;
                let _ = self.alerts.set_enabled(false);
                self.warn("Could not update notification settings. Alerts are off.");
            }
        }
    }

    pub fn update(&mut self, v: &Value) {
        let tag = string(&v["@extra"]);
        if tag.starts_with("msg:media:") || kind(v) == "updateFile" {
            if let Some((file, status, note, saved_path)) = self.transfers.update(v) {
                for m in self.messages.values_mut() {
                    if let Some(a) = &mut m.row.attachment
                        && a.file_id == file
                    {
                        a.status = status;
                        if saved_path.is_some() {
                            a.saved_path = saved_path.clone();
                        }
                        self.dirty = true;
                    }
                }
                if let Some(note) = note {
                    self.warn(note);
                }
            }
            return;
        }
        if tag.starts_with("msg:") {
            self.reply(tag, v);
            return;
        }
        match kind(v) {
            "updateNewChat" => self.add_chat(&v["chat"]),
            "updateSupergroup" => {
                let sg = &v["supergroup"];
                let sg_id = number(&sg["id"]);
                if sg_id == 0 {
                    return;
                }
                let is_channel = sg["is_channel"] == true;
                let is_forum = sg["is_forum"] == true && !is_channel;
                let member_count = number(&sg["member_count"]).max(0) as u32;
                self.supergroups.insert(
                    sg_id,
                    SupergroupMeta {
                        is_channel,
                        is_forum,
                        member_count,
                    },
                );
                let mut open_topics_for = None;
                for c in self.chats.values_mut() {
                    if c.supergroup_id == sg_id {
                        let was_forum = c.row.is_forum;
                        c.row.member_count = member_count;
                        c.row.is_forum = is_forum;
                        c.row.kind = if is_channel {
                            ChatKind::Channel
                        } else if is_forum {
                            ChatKind::Forum
                        } else {
                            ChatKind::Group
                        };
                        if !was_forum
                            && is_forum
                            && self.active == Some(c.row.id)
                            && self.active_topic.is_none()
                            && !self.viewing_all_messages
                        {
                            open_topics_for = Some(c.row.id);
                        }
                        self.dirty = true;
                    }
                }
                if let Some(chat_id) = open_topics_for {
                    self.load_topics(chat_id, false);
                }
            }
            "updateBasicGroup" => {
                let bg = &v["basic_group"];
                let bg_id = number(&bg["id"]);
                if bg_id == 0 {
                    return;
                }
                let member_count = number(&bg["member_count"]).max(0) as u32;
                self.basic_groups.insert(bg_id, member_count);
                for c in self.chats.values_mut() {
                    if c.basic_group_id == bg_id {
                        c.row.member_count = member_count;
                        self.dirty = true;
                    }
                }
            }
            "updateForumTopicInfo" => {
                if self.active == Some(number(&v["chat_id"])) {
                    let info = &v["info"];
                    let tid = number(&info["message_thread_id"]);
                    if tid != 0 {
                        let entry = self.topics.entry(tid).or_insert_with(|| ForumTopic {
                            thread_id: tid,
                            ..Default::default()
                        });
                        entry.name = string(&info["name"]).into();
                        entry.closed = info["is_closed"] == true;
                        entry.is_general = info["is_general"] == true;
                        self.dirty = true;
                    }
                }
            }
            "updateForumTopic" => {
                if self.active == Some(number(&v["chat_id"])) {
                    let tid = number(&v["message_thread_id"]);
                    if tid != 0 {
                        let entry = self.topics.entry(tid).or_insert_with(|| ForumTopic {
                            thread_id: tid,
                            ..Default::default()
                        });
                        if !v["is_pinned"].is_null() {
                            entry.pinned = v["is_pinned"] == true;
                        }
                        if !v["unread_count"].is_null() {
                            entry.unread = number(&v["unread_count"]).max(0) as u32;
                        }
                        if !v["last_read_inbox_message_id"].is_null()
                            && number(&v["unread_count"]) == 0
                        {
                            entry.unread = 0;
                        }
                        self.dirty = true;
                    }
                }
            }
            "updateConnectionState" => {
                let next = match kind(&v["state"]) {
                    "connectionStateReady" => ConnectionState::Ready,
                    "connectionStateConnecting" | "connectionStateConnectingToProxy" => {
                        ConnectionState::Connecting
                    }
                    "connectionStateUpdating" => ConnectionState::Updating,
                    "connectionStateWaitingForNetwork" => ConnectionState::WaitingForNetwork,
                    _ => self.connection,
                };
                if next != self.connection {
                    self.connection = next;
                    self.dirty = true;
                }
            }
            "updateUserStatus" => {
                let id = number(&v["user_id"]);
                if id != 0 {
                    let (status, online) = parse_user_status(&v["status"]);
                    self.user_statuses.insert(id, (status.clone(), online));
                    for c in self.chats.values_mut() {
                        if c.private_user_id == id {
                            c.row.status = status.clone();
                            c.row.online = online;
                            self.dirty = true;
                        }
                    }
                }
            }
            "updateUser" => {
                let u = &v["user"];
                let id = number(&u["id"]);
                let name = format!("{} {}", string(&u["first_name"]), string(&u["last_name"]));
                if self.users.len() >= USER_LIMIT && !self.users.contains_key(&id) {
                    self.users.pop_first();
                }
                self.users.insert(id, name.trim().into());
                if !u["status"].is_null() && id != 0 {
                    let (status, online) = parse_user_status(&u["status"]);
                    self.user_statuses.insert(id, (status.clone(), online));
                    for c in self.chats.values_mut() {
                        if c.private_user_id == id {
                            c.row.status = status.clone();
                            c.row.online = online;
                            self.dirty = true;
                        }
                    }
                }
                self.dirty |= self.messages.values().any(|m| m.user == id);
            }
            "updateNewMessage" => self.live(&v["message"], 0, false),
            "updateMessageSendSucceeded" | "updateMessageSendFailed" => {
                let failed = kind(v) == "updateMessageSendFailed";
                self.live(&v["message"], number(&v["old_message_id"]), failed);
                if failed {
                    self.warn("Message not sent.");
                }
            }
            "updateMessageContent" => self.edit(v),
            "updateMessageEdited" => {
                if self.active == Some(number(&v["chat_id"]))
                    && let Some(m) = self.messages.get_mut(&number(&v["message_id"]))
                {
                    m.row.edited = number(&v["edit_date"]) > 0;
                    self.dirty = true;
                }
            }
            "updateMessageInteractionInfo" => {
                if self.active == Some(number(&v["chat_id"]))
                    && let Some(m) = self.messages.get_mut(&number(&v["message_id"]))
                {
                    m.row.reactions = parse_reactions(&v["interaction_info"]);
                    self.dirty = true;
                }
            }
            "updateMessageIsPinned" => {
                if self.active == Some(number(&v["chat_id"])) {
                    let chat_id = number(&v["chat_id"]);
                    let msg_id = number(&v["message_id"]);
                    if v["is_pinned"] == true {
                        self.load_pinned(chat_id);
                    } else if self
                        .pinned_message
                        .as_ref()
                        .is_some_and(|p| p.message_id == msg_id)
                    {
                        self.pinned_message = None;
                        self.dirty = true;
                    }
                }
            }
            "updateDeleteMessages" if v["from_cache"] != true => {
                for id in list(&v["message_ids"]) {
                    self.remove(number(&v["chat_id"]), number(id));
                }
            }
            "updateScopeNotificationSettings" => {
                let mute = number(&v["notification_settings"]["mute_for"]) > 0;
                match kind(&v["scope"]) {
                    "notificationSettingsScopePrivateChats" => self.muted_private = mute,
                    "notificationSettingsScopeGroupChats" => self.muted_groups = mute,
                    "notificationSettingsScopeChannelChats" => self.muted_channels = mute,
                    _ => {}
                }
                self.dirty = true;
            }
            "updateNotification" | "updateNotificationGroup" => {
                let note = self.alerts.update(v, |id| {
                    self.active != Some(id)
                        && self.chats.get(&id).is_some_and(|c| {
                            c.order > 0
                                && !c.is_muted(
                                    self.muted_private,
                                    self.muted_groups,
                                    self.muted_channels,
                                )
                        })
                });
                if let Some(note) = note {
                    self.warn(note);
                }
            }
            t if t.starts_with("updateChat") => self.chat_update(v),
            _ => {}
        }
    }

    pub fn tick(&mut self) {
        for c in self.chats.values_mut() {
            if c.typing_since
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(6))
            {
                c.typing_since = None;
                c.row.typing = false;
                self.dirty = true;
            }
        }
    }

    pub fn snapshot(&mut self) -> Option<Snapshot> {
        if !self.dirty
            || self
                .published
                .is_some_and(|t| t.elapsed() < Duration::from_millis(50))
        {
            return None;
        }
        let mut chats: Vec<_> = self
            .chats
            .values()
            .filter(|c| c.order > 0 || c.archive_order > 0)
            .collect();
        chats.sort_unstable_by_key(|c| std::cmp::Reverse((c.order.max(c.archive_order), c.row.id)));
        let active_read_outbox = self
            .active
            .and_then(|id| self.chats.get(&id))
            .map_or(0, |c| c.last_read_outbox_id);
        let resolve_sender = |entry: &Entry| -> Arc<str> {
            if entry.row.outgoing {
                "You".into()
            } else {
                self.users
                    .get(&entry.user)
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .or_else(|| {
                        self.chats
                            .get(&entry.sender_chat)
                            .map(|c| c.row.title.clone())
                    })
                    .or_else(|| {
                        self.chats
                            .get(&self.active?)
                            .filter(|c| matches!(c.row.kind, ChatKind::Private | ChatKind::Channel))
                            .map(|c| c.row.title.clone())
                    })
                    .unwrap_or_else(|| "Unknown sender".into())
            }
        };
        let messages = self
            .messages
            .values()
            .map(|entry| {
                let mut m = entry.row.clone();
                m.read =
                    m.outgoing && !m.pending && !m.failed && m.id > 0 && m.id <= active_read_outbox;
                m.sender = resolve_sender(entry);
                if entry.reply_to_id > 0 {
                    m.reply_to = Some(
                        if let Some(target) = self.messages.get(&entry.reply_to_id) {
                            let snippet: String = target
                                .row
                                .text
                                .replace('\n', " ")
                                .chars()
                                .take(80)
                                .collect();
                            ReplyInfo {
                                message_id: entry.reply_to_id,
                                sender: resolve_sender(target),
                                snippet: if snippet.is_empty() {
                                    "Attachment".into()
                                } else {
                                    snippet.into()
                                },
                            }
                        } else {
                            ReplyInfo {
                                message_id: entry.reply_to_id,
                                sender: "Message".into(),
                                snippet: "Quoted message".into(),
                            }
                        },
                    );
                }
                m
            })
            .collect();
        let mut topics: Vec<ForumTopic> = self.topics.values().cloned().collect();
        topics.sort_unstable_by_key(|t| std::cmp::Reverse((t.pinned, t.last_date, t.thread_id)));
        self.dirty = false;
        self.published = Some(Instant::now());
        Some(Snapshot {
            connection: self.connection,
            chats: chats
                .into_iter()
                .map(|c| {
                    let mut row = c.row.clone();
                    row.muted =
                        c.is_muted(self.muted_private, self.muted_groups, self.muted_channels);
                    row
                })
                .collect(),
            active: self.active,
            active_topic: self.active_topic,
            viewing_all_messages: self.viewing_all_messages,
            topics,
            loading_topics: self.topics_loading.is_some(),
            more_topics: self.more_topics,
            pinned_message: self.pinned_message.clone(),
            jump_target: self.jump_target,
            global_search_results: self.global_search_results.clone(),
            searching_global: self.global_search_req.is_some(),
            contact_results: self.contact_results.clone(),
            searching_contacts: self.contact_req.is_some() || self.pubchat_req.is_some(),
            messages,
            loading_chats: self.loading.is_some(),
            loading_history: self.history.is_some(),
            more_chats: self.more,
            more_history: self.older,
            detached: self.detached,
            notifications: self.notifications,
            notice: self.notice.take(),
        })
    }
}
