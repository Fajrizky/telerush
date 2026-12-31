use super::conversation::{Conversation, History};
use super::td_parse::{build_formatted_text, forum_topic_param, number, preview, string};
use super::{Engine, PAGE};
use crate::messaging::{ForumTopic, Reaction, Request, Transfer, media};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

impl Engine {
    pub(super) fn queue(&mut self, purpose: &str, mut v: Value) -> String {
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

    pub(super) fn warn(&mut self, notice: &'static str) {
        self.notice = Some(notice);
        self.dirty = true;
    }

    pub(super) fn close(&mut self) {
        if let Some(chat) = self.active.take() {
            self.queue("close", json!({"@type":"closeChat","chat_id":chat}));
        }
        self.active_topic = None;
        self.viewing_all_messages = false;
        self.topics.clear();
        self.topics_loading = None;
        self.topics_query.clear();
        self.create_topic_req = None;
        self.more_topics = false;
        self.topics_offset = (0, 0, 0);
        self.pinned_message = None;
        self.pinned_req = None;
        self.jump_target = None;
        self.messages.clear();
        self.read_seen.clear();
        self.read_seen_chats.clear();
        self.history = None;
        self.older = false;
        self.detached = false;
        self.typed = None;
        self.dirty = true;
    }

    pub(super) fn load_topics(&mut self, chat: i64, more: bool) {
        let (offset_date, offset_message_id, offset_forum_topic_id) = if more {
            self.topics_offset
        } else {
            self.topics.clear();
            self.topics_offset = (0, 0, 0);
            self.more_topics = false;
            (0, 0, 0)
        };
        let query = self.topics_query.clone();
        let tag = self.queue(
            "topics",
            json!({
                "@type":"getForumTopics",
                "chat_id":chat,
                "query":query,
                "icon_custom_emoji_id":0,
                "exclude_open":false,
                "exclude_closed":false,
                "offset_date":offset_date,
                "offset_message_id":offset_message_id,
                "offset_forum_topic_id":offset_forum_topic_id,
                "limit":PAGE
            }),
        );
        self.topics_loading = Some(tag);
        self.dirty = true;
    }

    pub(super) fn parse_topic(raw: &Value) -> Option<ForumTopic> {
        let info = &raw["info"];
        let thread_id = match number(&info["forum_topic_id"]) {
            0 => number(&info["message_thread_id"]),
            id => id,
        };
        if thread_id == 0 {
            return None;
        }
        let last_msg = &raw["last_message"];
        let last_message_id = number(&last_msg["id"]);
        Some(ForumTopic {
            thread_id,
            name: string(&info["name"]).into(),
            unread: number(&raw["unread_count"]).max(0) as u32,
            pinned: raw["is_pinned"] == true,
            closed: info["is_closed"] == true,
            is_general: info["is_general"] == true,
            preview: if last_message_id != 0 {
                preview(&last_msg["content"])
            } else {
                Arc::default()
            },
            last_date: number(&last_msg["date"]),
            last_message_id,
        })
    }

    pub(super) fn load_pinned(&mut self, chat: i64) {
        let tag = self.queue(
            "pinned",
            json!({"@type":"getChatPinnedMessage","chat_id":chat}),
        );
        self.pinned_req = Some(tag);
    }

    pub(super) fn load(&mut self, chat: i64, before: i64) {
        let request = if let Some(topic_id) = self.active_topic {
            json!({
                "@type":"getForumTopicHistory",
                "chat_id":chat,
                "forum_topic_id":topic_id,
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

    pub(super) fn load_jump(&mut self, chat: i64, message_id: i64) {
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

    pub(super) fn send(&mut self, chat: i64, content: Value) {
        self.send_with_reply(chat, content, None);
    }

    pub(super) fn send_with_reply(&mut self, chat: i64, content: Value, reply_to: Option<i64>) {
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
            req["topic_id"] = forum_topic_param(tid);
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

    pub(super) fn target(&self, chat: i64) -> Option<&Conversation> {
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
                let mut req = json!({
                    "@type":"setChatDraftMessage",
                    "chat_id":chat,
                    "draft_message":draft_message
                });
                if thread_id != 0 {
                    req["topic_id"] = forum_topic_param(thread_id);
                }
                self.queue("draft", req);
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
                if self.topics.is_empty() && self.topics_loading.is_none() {
                    self.load_topics(chat, false);
                }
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
            Request::RefreshTopics(chat) if self.active == Some(chat) => {
                self.load_topics(chat, false);
            }
            Request::SearchTopics { chat, query } if self.active == Some(chat) => {
                self.topics_query = query.trim().to_owned();
                self.load_topics(chat, false);
            }
            Request::CreateTopic { chat, name } if self.active == Some(chat) => {
                let trimmed = name.trim();
                if trimmed.is_empty() || trimmed.chars().count() > 128 {
                    self.warn("Enter a topic name of up to 128 characters.");
                } else {
                    let tag = self.queue(
                        "create_topic",
                        json!({
                            "@type":"createForumTopic",
                            "chat_id":chat,
                            "name":trimmed,
                            "is_name_implicit":false,
                            "icon":{"@type":"forumTopicIcon","color":0x6FB9F0,"custom_emoji_id":0}
                        }),
                    );
                    self.create_topic_req = Some(tag);
                    self.dirty = true;
                }
            }
            Request::ToggleTopicPinned {
                chat,
                thread_id,
                pinned,
            } if self.active == Some(chat) && thread_id != 0 => {
                if let Some(topic) = self.topics.get_mut(&thread_id) {
                    topic.pinned = pinned;
                    self.dirty = true;
                }
                self.queue(
                    "pin_topic",
                    json!({
                        "@type":"toggleForumTopicIsPinned",
                        "chat_id":chat,
                        "forum_topic_id":thread_id,
                        "is_pinned":pinned
                    }),
                );
            }
            Request::ToggleTopicClosed {
                chat,
                thread_id,
                closed,
            } if self.active == Some(chat) && thread_id != 0 => {
                if let Some(topic) = self.topics.get_mut(&thread_id) {
                    topic.closed = closed;
                    self.dirty = true;
                }
                self.queue(
                    "close_topic",
                    json!({
                        "@type":"toggleForumTopicIsClosed",
                        "chat_id":chat,
                        "forum_topic_id":thread_id,
                        "is_closed":closed
                    }),
                );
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
                let is_forum = self.chats.get(&chat).is_some_and(|c| c.row.is_forum);
                if self.active != Some(chat) {
                    self.close();
                    self.active = Some(chat);
                    self.queue("open", json!({"@type":"openChat","chat_id":chat}));
                    self.load_pinned(chat);
                }
                if is_forum && self.active_topic.is_none() {
                    self.viewing_all_messages = true;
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
            Request::Resend { chat, message } => {
                let valid = self.active == Some(chat)
                    && self.target(chat).is_some_and(|c| c.row.can_send)
                    && self
                        .messages
                        .get(&message)
                        .is_some_and(|m| m.row.outgoing && m.row.failed && m.row.retry_allowed);
                if !valid {
                    self.warn("This message can’t be retried yet.");
                } else {
                    self.queue(
                        "resend",
                        json!({
                            "@type":"resendMessages",
                            "chat_id":chat,
                            "message_ids":[message],
                            "quote":null,
                            "paid_message_star_count":0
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
                if self.active != Some(chat) || !self.target(chat).is_some_and(|c| !c.protected) {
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
                        a.status = Transfer::Downloading;
                        a.progress = None;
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
                    req["topic_id"] = forum_topic_param(tid);
                }
                self.queue("typing", req);
            }
            Request::Read { chat, ids } if self.target(chat).is_some() => {
                let mut visible = Vec::new();
                if self.read_seen.contains_key(&chat) {
                    self.read_seen_chats.retain(|seen_chat| *seen_chat != chat);
                } else if self.read_seen.len() >= 8
                    && let Some(oldest) = self.read_seen_chats.pop_front()
                {
                    self.read_seen.remove(&oldest);
                }
                self.read_seen_chats.push_back(chat);
                let seen = self.read_seen.entry(chat).or_default();
                for id in ids {
                    if self
                        .messages
                        .get(&id)
                        .is_some_and(|m| !m.row.outgoing && !m.row.pending && !m.row.failed)
                        && !seen.contains(&id)
                        && !visible.contains(&id)
                    {
                        visible.push(id);
                    }
                }
                for id in &visible {
                    seen.push_back(*id);
                    if seen.len() > 2048 {
                        seen.pop_front();
                    }
                }
                let source = if self.active_topic.is_some() {
                    "messageSourceForumTopicHistory"
                } else {
                    "messageSourceChatHistory"
                };
                for chunk in visible.chunks(100) {
                    self.queue(
                        "read",
                        json!({
                            "@type":"viewMessages","chat_id":chat,"message_ids":chunk,
                            "source":{"@type":source},"force_read":false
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
}
