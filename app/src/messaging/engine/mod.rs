mod conversation;
mod requests;
mod td_parse;
mod updates;

#[cfg(test)]
mod tests;

use super::{
    ChatKind, ConnectionState, ContactHit, ForumTopic, PinnedMessage, ReplyInfo, SearchHit,
    Snapshot, media, notifications::Alerts,
};
#[cfg(test)]
use super::{EntityKind, Request, RichMedia};
use conversation::{Conversation, Entry, History, SupergroupMeta};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(test)]
use td_parse::{build_formatted_text, kind, number, parse_entities, parse_rich_media, string};

pub(super) const PAGE: usize = 50;
pub(super) const WINDOW: usize = 300;
pub(super) const CHAT_LIMIT: usize = 4096;
pub(super) const USER_LIMIT: usize = 8192;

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
    topics_query: String,
    create_topic_req: Option<String>,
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
    read_seen: HashMap<i64, VecDeque<i64>>,
    read_seen_chats: VecDeque<i64>,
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
