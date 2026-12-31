use super::platform::FileChoice;
use crate::ui::filters::{Folder, SortOrder};
use crate::ui::format::{format_bytes, format_time_hhmm};
use rune::{Pixels, ScrollAnchor, TextEdit, Tx};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use telerush_rune::diagnostics::Diagnostics;
use telerush_rune::messaging::{
    Attachment, Chat, ForumTopic, Message, Preview, ReplyInfo, Snapshot,
};

#[derive(Default)]
pub(in crate::login) struct Inbox {
    pub(super) snapshot: Snapshot,
    pub(super) selected: Option<i64>,
    pub(super) last_chat: Option<i64>,
    pub(super) list_anchor: Option<ScrollAnchor>,
    pub(super) search: TextEdit,
    pub(super) folder: Folder,
    pub(super) sort: SortOrder,
    pub(super) pinned: HashSet<i64>,
    pub(super) find_open: bool,
    pub(super) find: TextEdit,
    pub(super) find_active: usize,
    pub(super) selected_message: Option<i64>,
    pub(super) highlighted_message: Option<i64>,
    pub(super) copied_msg: Option<(i64, i64)>,
    pub(super) editing_message: Option<(i64, i64)>,
    pub(super) edit_draft: Option<TextEdit>,
    pub(super) deleting_message: Option<(i64, i64)>,
    pub(super) replying_to: Option<(i64, ReplyInfo)>,
    pub(super) forwarding: Option<(i64, i64, Arc<str>)>,
    pub(super) global_search_open: bool,
    pub(super) new_chat_open: bool,
    pub(super) new_chat_query: TextEdit,
    pub(super) confirm_leave: Option<i64>,
    pub(super) confirm_url: Option<String>,
    pub(super) info_open: bool,
    pub(super) viewer_copied: bool,
    pub(super) settings_open: bool,
    pub(super) settings_notice: Option<&'static str>,
    pub(super) diagnostics_open: bool,
    pub(super) diagnostics_paused: bool,
    pub(super) diagnostics_stop: Option<Arc<AtomicBool>>,
    pub(super) diagnostics: Diagnostics,
    pub(super) diagnostics_status: Option<&'static str>,
    pub(super) viewing_attachment: Option<AttachmentView>,
    pub(super) thumbnails: HashMap<PathBuf, (u32, u32, Pixels)>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) thumb_pending: HashSet<PathBuf>,
    pub(super) narrow: Cell<bool>,
    pub(super) drafts: HashMap<i64, TextEdit>,
    pub(super) topic_drafts: HashMap<(i64, i64), TextEdit>,
    pub(super) last_topic: Option<i64>,
    pub(super) topic_search: TextEdit,
    pub(super) new_topic_open: bool,
    pub(super) new_topic_name: TextEdit,
    pub(super) draft: TextEdit,
    pub(super) choosing: Option<Arc<()>>,
    pub(super) file: Option<FileChoice>,
    pub(super) error: Option<&'static str>,
    pub(super) focus_message: bool,
    pub(super) account_open: bool,
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.stop_diagnostics_poller();
        self.clear_file();
    }
}

impl Inbox {
    pub(super) fn stop_diagnostics_poller(&mut self) {
        if let Some(stop) = self.diagnostics_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn clear_file(&mut self) {
        if let Some(old) = self.file.take() {
            old.cleanup_temp();
        }
    }

    pub(super) fn set_file(&mut self, choice: Option<FileChoice>) {
        self.clear_file();
        self.file = choice;
    }
}

pub(super) struct AttachmentView {
    pub(super) opener_key: String,
    pub(super) label: Arc<str>,
    pub(super) file_name: Option<Arc<str>>,
    pub(super) mime_type: Option<Arc<str>>,
    pub(super) size: u64,
    pub(super) dimensions: Option<(u32, u32)>,
    pub(super) saved_path: Option<PathBuf>,
    pub(super) preview: Preview,
}

pub(super) fn message_meta_text(m: &Message) -> String {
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

pub(super) fn attachment_summary(file: &Attachment) -> String {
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

pub(super) fn plain_name(name: &str) -> String {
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

pub(super) fn chat_accessible_label(chat: &Chat) -> String {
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

pub(super) fn opening_status(failed: bool) -> &'static str {
    if failed {
        "Couldn’t open this chat."
    } else {
        "Opening chat…"
    }
}

pub(super) fn chat_key(id: i64) -> String {
    format!("chat-{id}")
}
pub(super) fn message_key(chat: i64, id: i64) -> String {
    format!("msg-{chat}-{id}")
}

pub(super) fn messages_version(messages: &[Message]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    messages.len().hash(&mut h);
    for m in messages {
        m.id.hash(&mut h);
        m.topic_id.hash(&mut h);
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

pub(super) fn topic_key(chat: i64, thread_id: i64) -> String {
    format!("topic-{chat}-{thread_id}")
}

pub(super) fn chats_version(inbox: &Inbox, row_indices: &[usize]) -> u64 {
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
pub(super) fn field_key(id: i64) -> String {
    format!("draft-{id}")
}
pub(super) fn timeline_key(id: i64) -> String {
    format!("history-{id}")
}

impl Inbox {
    pub(super) fn active(&self, id: i64) -> Option<&Chat> {
        if self.selected != Some(id) || self.snapshot.active != Some(id) {
            return None;
        }
        self.snapshot.chats.iter().find(|c| c.id == id)
    }

    pub(super) fn draft_text(&self, id: i64) -> Option<&str> {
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

    pub(super) fn has_draft(&self, id: i64) -> bool {
        self.draft_text(id).is_some()
    }

    pub(super) fn is_pinned(&self, c: &Chat) -> bool {
        c.pinned || self.pinned.contains(&c.id)
    }

    pub(super) fn filtered_chat_indices(&self) -> Vec<usize> {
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

    pub(super) fn folder_counts(&self) -> (usize, usize, usize, usize) {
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

    pub(super) fn filtered_topics(&self) -> Vec<&ForumTopic> {
        let query = self.topic_search.text.trim().to_lowercase();
        self.snapshot
            .topics
            .iter()
            .filter(|t| {
                query.is_empty()
                    || plain_name(&t.name).to_lowercase().contains(&query)
                    || plain_name(&t.preview).to_lowercase().contains(&query)
            })
            .collect()
    }

    pub(super) fn find_matches(&self, chat: i64) -> Vec<i64> {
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

    pub(in crate::login) fn update(&mut self, next: Snapshot, tx: &mut Tx) {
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
            if c.is_forum
                && self.snapshot.active_topic.is_none()
                && !self.snapshot.viewing_all_messages
            {
                tx.focus_when_shown("topic-search", true);
            } else {
                tx.focus(
                    if c.can_send {
                        field_key(id)
                    } else {
                        timeline_key(id)
                    },
                    true,
                );
            }
            self.focus_message = false;
        } else if first
            && self.selected.is_none()
            && let Some(c) = self.snapshot.chats.first()
        {
            tx.focus(chat_key(c.id), true);
        }
    }
}
