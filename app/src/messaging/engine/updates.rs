use super::conversation::{Conversation, Entry, History, SupergroupMeta};
use super::td_parse::{
    kind, list, message_forum_topic_id, number, parse_reactions, parse_user_status, preview,
    string, text,
};
use super::{CHAT_LIMIT, Engine, USER_LIMIT, WINDOW};
use crate::messaging::{
    Chat, ChatKind, ConnectionState, ContactHit, ForumTopic, PinnedMessage, Request, SearchHit,
};
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

impl Engine {
    pub(super) fn add_chat(&mut self, v: &Value) {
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

    pub(super) fn chat_update(&mut self, v: &Value) {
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
            "updateChatViewAsTopics" if c.supergroup_id != 0 && c.row.kind != ChatKind::Channel => {
                let was_forum = c.row.is_forum;
                let sg_is_forum = self
                    .supergroups
                    .get(&c.supergroup_id)
                    .is_some_and(|m| m.is_forum);
                let is_forum = v["view_as_topics"] == true || sg_is_forum;
                c.row.is_forum = is_forum;
                c.row.kind = if is_forum {
                    ChatKind::Forum
                } else {
                    ChatKind::Group
                };
                if !was_forum
                    && is_forum
                    && self.active == Some(id)
                    && self.active_topic.is_none()
                    && !self.viewing_all_messages
                    && self.topics_loading.is_none()
                {
                    self.dirty = true;
                    self.load_topics(id, false);
                    return;
                }
            }
            _ => return,
        }
        if c.order == 0 && c.archive_order == 0 && self.active == Some(id) {
            self.close();
        }
        self.dirty = true;
    }

    pub(super) fn remember(&mut self, id: i64, content: Option<&Value>) {
        if let Some(h) = &mut self.history {
            if h.changes.len() >= WINDOW {
                self.history = None;
                self.warn("History changed. Reload the conversation.");
            } else {
                h.changes.insert(id, content.cloned());
            }
        }
    }

    pub(super) fn remove(&mut self, chat: i64, id: i64) {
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

    pub(super) fn edit(&mut self, v: &Value) {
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

    pub(super) fn live(&mut self, v: &Value, old: i64, failed: bool) {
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
        let msg_topic_id = message_forum_topic_id(v);
        if self.active == Some(chat)
            && msg_topic_id != 0
            && let Some(topic) = self.topics.get_mut(&msg_topic_id)
        {
            let msg_date = number(&v["date"]);
            if id >= topic.last_message_id || msg_date >= topic.last_date {
                topic.last_message_id = id;
                topic.last_date = msg_date;
                topic.preview = preview(&v["content"]);
                if old == 0 && self.active_topic != Some(msg_topic_id) && v["is_outgoing"] != true {
                    topic.unread = topic.unread.saturating_add(1);
                }
                self.dirty = true;
            }
        }
        if self.active != Some(chat) || (self.detached && !self.messages.contains_key(&id)) {
            return;
        }
        if let Some(tid) = self.active_topic
            && msg_topic_id != tid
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

    pub(super) fn apply_history(&mut self, v: &Value, h: History) {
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
                    .is_some_and(|tid| message_forum_topic_id(raw) != tid)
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

    pub(super) fn reply(&mut self, tag: &str, v: &Value) {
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
                let next_tid = match number(&v["next_offset_forum_topic_id"]) {
                    0 => number(&v["next_offset_message_thread_id"]),
                    id => id,
                };
                self.topics_offset = (next_date, next_msg, next_tid);
                self.more_topics =
                    !items.is_empty() && (next_date != 0 || next_msg != 0 || next_tid != 0);
            } else if kind(v) == "error" {
                self.more_topics = false;
                self.warn("Could not load topics. Try again.");
            }
            self.dirty = true;
        } else if self.create_topic_req.as_deref() == Some(tag) {
            self.create_topic_req = None;
            if kind(v) == "forumTopicInfo" {
                let chat_id = number(&v["chat_id"]);
                let tid = match number(&v["forum_topic_id"]) {
                    0 => number(&v["message_thread_id"]),
                    id => id,
                };
                if tid != 0 && (chat_id == 0 || self.active == Some(chat_id)) {
                    let topic = ForumTopic {
                        thread_id: tid,
                        name: string(&v["name"]).into(),
                        closed: v["is_closed"] == true,
                        is_general: v["is_general"] == true,
                        ..Default::default()
                    };
                    self.topics.insert(tid, topic);
                    if let Some(active) = self.active {
                        self.active_topic = Some(tid);
                        self.viewing_all_messages = false;
                        self.load(active, 0);
                    }
                }
            } else if kind(v) == "error" {
                self.warn("Could not create topic. Check community permissions.");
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
            if let Some((file, status, progress, note, saved_path)) = self.transfers.update(v) {
                for m in self.messages.values_mut() {
                    if let Some(a) = &mut m.row.attachment
                        && a.file_id == file
                    {
                        a.status = status;
                        a.progress = progress;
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
                let info = &v["info"];
                let chat_id = match number(&info["chat_id"]) {
                    0 => number(&v["chat_id"]),
                    id => id,
                };
                if self.active == Some(chat_id) {
                    let tid = match number(&info["forum_topic_id"]) {
                        0 => number(&info["message_thread_id"]),
                        id => id,
                    };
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
                    let tid = match number(&v["forum_topic_id"]) {
                        0 => number(&v["message_thread_id"]),
                        id => id,
                    };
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
                        } else if !v["last_read_inbox_message_id"].is_null() {
                            let last_read = number(&v["last_read_inbox_message_id"]);
                            if last_read > 0
                                && (entry.last_message_id == 0
                                    || last_read >= entry.last_message_id)
                            {
                                entry.unread = 0;
                            }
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
}
