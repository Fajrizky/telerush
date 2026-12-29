use super::fixtures::*;
use crate::ui::filters::{Folder, SortOrder};
use rune::{Key, KeyEvent, PopupItem, PopupMenu, ScrollAnchor, TextEdit, Tx};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use telerush_fixtures::{
    CHAT_COUNT, MAX_WINDOW, MESSAGES_PER_CHAT as HISTORY, chat_title, message,
};
#[cfg(not(test))]
use telerush_rune::diagnostics;
use telerush_rune::diagnostics::Diagnostics;
use telerush_rune::settings::{
    AppConfig, Appearance, Density, SendShortcut, SidebarWidth, TextScale,
};

pub(in crate::demo) fn sidebar_list_width(s: &State, window_width: f32) -> f32 {
    s.sidebar_width.width().min(window_width * 0.42)
}

pub(in crate::demo) fn sidebar_total_width(s: &State, window_width: f32) -> f32 {
    56.0 + 1.0 + sidebar_list_width(s, window_width)
}

pub(in crate::demo) struct State {
    pub(in crate::demo) empty: bool,
    pub(in crate::demo) selected: Option<usize>,
    pub(in crate::demo) last_chat: usize,
    pub(in crate::demo) page: usize,
    pub(in crate::demo) appearance: Appearance,
    pub(in crate::demo) appearance_open: bool,
    pub(in crate::demo) text_size: TextScale,
    pub(in crate::demo) density: Density,
    pub(in crate::demo) sidebar_width: SidebarWidth,
    pub(in crate::demo) send_shortcut: SendShortcut,
    pub(in crate::demo) persist_settings: bool,
    pub(in crate::demo) settings_open: bool,
    pub(in crate::demo) settings_status: Option<&'static str>,
    pub(in crate::demo) diagnostics_open: bool,
    pub(in crate::demo) diagnostics_status: Option<&'static str>,
    pub(in crate::demo) diagnostics_paused: bool,
    pub(in crate::demo) diagnostics_stop: Option<Arc<AtomicBool>>,
    pub(in crate::demo) app_handle: Option<rune::AppHandle<State>>,
    pub(in crate::demo) diagnostics: Diagnostics,
    pub(in crate::demo) list_anchor: Option<ScrollAnchor>,
    pub(in crate::demo) search: TextEdit,
    pub(in crate::demo) pinned: BTreeSet<usize>,
    pub(in crate::demo) muted: BTreeSet<usize>,
    pub(in crate::demo) archived: BTreeSet<usize>,
    pub(in crate::demo) custom_chats: Vec<usize>,
    pub(in crate::demo) custom_titles: HashMap<usize, String>,
    pub(in crate::demo) new_chat_open: bool,
    pub(in crate::demo) new_chat_name: TextEdit,
    pub(in crate::demo) sidebar_status: Option<&'static str>,
    pub(in crate::demo) folder: Folder,
    pub(in crate::demo) sort_order: SortOrder,
    pub(in crate::demo) find_open: bool,
    pub(in crate::demo) find_query: TextEdit,
    pub(in crate::demo) find_index: usize,
    pub(in crate::demo) selected_message: Option<usize>,
    pub(in crate::demo) editing_message: Option<usize>,
    pub(in crate::demo) confirm_delete: Option<usize>,
    pub(in crate::demo) confirm_link: Option<String>,
    pub(in crate::demo) link_return_key: Option<String>,
    pub(in crate::demo) info_open: bool,
    pub(in crate::demo) edited_overrides: HashMap<(usize, usize), String>,
    pub(in crate::demo) deleted_messages: BTreeSet<(usize, usize)>,
    pub(in crate::demo) drop_error: Option<&'static str>,
    pub(in crate::demo) reply_to: Option<ReplyQuote>,
    pub(in crate::demo) pending_attachment: Option<DemoAttachment>,
    pub(in crate::demo) viewer: Option<DemoAttachment>,
    pub(in crate::demo) viewer_return_key: Option<String>,
    pub(in crate::demo) viewer_copied: bool,
    pub(in crate::demo) read_chats: BTreeSet<usize>,
    pub(in crate::demo) composer_error: Option<&'static str>,
    pub(in crate::demo) copied_index: Option<usize>,
    pub(in crate::demo) last_narrow: Cell<bool>,
    pub(in crate::demo) draft: TextEdit,
    pub(in crate::demo) sent: HashMap<usize, Vec<SentMessage>>,
    pub(in crate::demo) drafts: HashMap<usize, TextEdit>,
    pub(in crate::demo) active_demo_topic: Option<usize>,
    pub(in crate::demo) demo_viewing_all: bool,
    pub(in crate::demo) demo_topic_drafts: HashMap<usize, TextEdit>,
    pub(in crate::demo) forwarding: Option<(usize, String)>,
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

pub(in crate::demo) fn chat_title_for(s: &State, chat: usize) -> String {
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

pub(in crate::demo) fn chat_preview(s: &State, chat: usize) -> String {
    if let Some(last) = s.sent.get(&chat).and_then(|v| v.last()) {
        format!("You: {}", last.text)
    } else if chat >= CHAT_COUNT {
        "No messages yet.".to_owned()
    } else {
        message(chat, HISTORY - 1)
    }
}

pub(in crate::demo) fn draft_snippet(s: &State, chat: usize) -> Option<String> {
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

pub(in crate::demo) fn has_draft(s: &State, chat: usize) -> bool {
    draft_snippet(s, chat).is_some()
}

pub(in crate::demo) fn total_unread_count(s: &State) -> usize {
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

pub(in crate::demo) enum FilteredChats {
    All,
    Subset(Vec<usize>),
}

impl FilteredChats {
    pub(in crate::demo) fn from_state(s: &State) -> Self {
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
            Folder::Muted => false,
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

    pub(in crate::demo) fn len(&self) -> usize {
        match self {
            Self::All => CHAT_COUNT,
            Self::Subset(v) => v.len(),
        }
    }

    pub(in crate::demo) fn get(&self, index: usize) -> Option<usize> {
        match self {
            Self::All => (index < CHAT_COUNT).then_some(index),
            Self::Subset(v) => v.get(index).copied(),
        }
    }

    pub(in crate::demo) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub(in crate::demo) fn list_version(s: &State, filtered: &FilteredChats) -> usize {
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

pub(in crate::demo) fn message_body_and_quote(
    s: &State,
    chat: usize,
    index: usize,
) -> (String, Option<&ReplyQuote>) {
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

pub(in crate::demo) fn find_matches(
    s: &State,
    chat: usize,
    start: usize,
    end: usize,
) -> Vec<usize> {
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
    pub(in crate::demo) fn total(&self, chat: usize) -> usize {
        let base = if chat >= CHAT_COUNT { 0 } else { HISTORY };
        base + self.sent.get(&chat).map_or(0, Vec::len)
    }

    pub(in crate::demo) fn message_count_unread(&self, chat: usize) -> usize {
        if self.read_chats.contains(&chat) {
            0
        } else {
            demo_initial_unread(chat)
        }
    }

    pub(in crate::demo) fn save_settings(&self) {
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

    pub(in crate::demo) fn apply_config(&mut self, cfg: AppConfig) {
        self.appearance = cfg.appearance;
        self.text_size = cfg.text_scale;
        self.density = cfg.density;
        self.send_shortcut = cfg.send_shortcut;
        self.sidebar_width = cfg.sidebar_width;
    }

    pub(in crate::demo) fn select_chat(&mut self, next: Option<usize>, tx: &mut Tx) {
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

    pub(in crate::demo) fn open_demo_topic(&mut self, tid: usize, tx: &mut Tx) {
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

    pub(in crate::demo) fn close_demo_topic(&mut self, tx: &mut Tx) {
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

    pub(in crate::demo) fn open_chat_context_menu(
        &mut self,
        chat: usize,
        anchor: rune::PointerPress,
        tx: &mut Tx,
    ) {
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

    pub(in crate::demo) fn open_message_context_menu(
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

    pub(in crate::demo) fn send(&mut self, tx: &mut Tx) {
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

    pub(in crate::demo) fn start_edit(&mut self, index: usize, body: String, tx: &mut Tx) {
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

    pub(in crate::demo) fn cancel_edit(&mut self, tx: &mut Tx) {
        self.editing_message = None;
        self.draft = TextEdit::default();
        if let Some(chat) = self.selected {
            tx.focus(field_key(chat), true);
        }
    }

    pub(in crate::demo) fn confirm_delete_message(&mut self, index: usize) {
        if let Some(chat) = self.selected {
            self.deleted_messages.insert((chat, index));
        }
        self.confirm_delete = None;
        self.selected_message = None;
    }

    pub(in crate::demo) fn open_link_confirm(
        &mut self,
        url: String,
        return_key: String,
        tx: &mut Tx,
    ) {
        self.confirm_link = Some(url);
        self.link_return_key = Some(return_key);
        tx.focus_when_shown("Cancel link", true);
    }

    pub(in crate::demo) fn cancel_link_confirm(&mut self, tx: &mut Tx) {
        self.confirm_link = None;
        if let Some(key) = self.link_return_key.take() {
            tx.focus_when_shown(key, true);
        }
    }

    pub(in crate::demo) fn confirm_open_link(&mut self, tx: &mut Tx) {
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

    pub(in crate::demo) fn open_info(&mut self, tx: &mut Tx) {
        self.info_open = true;
        tx.focus_when_shown("Close info", true);
    }

    pub(in crate::demo) fn close_info(&mut self, tx: &mut Tx) {
        self.info_open = false;
        tx.focus_when_shown("Info", true);
    }

    pub(in crate::demo) fn on_drop_files(&mut self, paths: &[PathBuf], tx: &mut Tx) {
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

    pub(in crate::demo) fn attach_sample(&mut self) {
        let content = "Sample local note attached in demo mode.\nNo files leave this Mac.\n";
        self.pending_attachment = Some(DemoAttachment {
            file_name: "sample-note.txt".to_owned(),
            mime_type: "text/plain".to_owned(),
            size: content.len(),
            dimensions: None,
            text_preview: Some(truncate_utf8_bytes(content, MAX_PREVIEW_BYTES)),
        });
    }

    pub(in crate::demo) fn open_viewer(
        &mut self,
        attachment: DemoAttachment,
        return_key: String,
        tx: &mut Tx,
    ) {
        self.viewer = Some(attachment);
        self.viewer_return_key = Some(return_key);
        self.viewer_copied = false;
        tx.focus_when_shown("Close viewer", true);
    }

    pub(in crate::demo) fn close_viewer(&mut self, tx: &mut Tx) {
        self.viewer = None;
        self.viewer_copied = false;
        if let Some(key) = self.viewer_return_key.take() {
            tx.focus_when_shown(key, true);
        }
    }

    pub(in crate::demo) fn toggle_pin(&mut self, chat: usize) {
        if !self.pinned.remove(&chat) {
            self.pinned.insert(chat);
        }
    }

    pub(in crate::demo) fn toggle_mute(&mut self, chat: usize) {
        if !self.muted.remove(&chat) {
            self.muted.insert(chat);
        }
    }

    pub(in crate::demo) fn toggle_archive(&mut self, chat: usize) {
        if !self.archived.remove(&chat) {
            self.archived.insert(chat);
        }
    }

    pub(in crate::demo) fn mark_all_read(&mut self) {
        for c in 0..CHAT_COUNT {
            self.read_chats.insert(c);
        }
        self.sidebar_status = Some("All chats marked as read.");
    }

    pub(in crate::demo) fn reset_filters(&mut self) {
        self.search = TextEdit::default();
        self.folder = Folder::All;
        self.sidebar_status = None;
    }

    pub(in crate::demo) fn create_local_chat(&mut self, tx: &mut Tx) {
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

    pub(in crate::demo) fn cancel_new_chat(&mut self, tx: &mut Tx) {
        self.new_chat_open = false;
        self.new_chat_name = TextEdit::default();
        tx.focus_when_shown("New chat", true);
    }

    pub(in crate::demo) fn close_find(&mut self, tx: &mut Tx) {
        self.find_open = false;
        self.find_query = TextEdit::default();
        self.find_index = 0;
        tx.focus("Find", true);
    }

    pub(in crate::demo) fn reset_find(&mut self) {
        self.find_open = false;
        self.find_query = TextEdit::default();
        self.find_index = 0;
        self.selected_message = None;
    }

    pub(in crate::demo) fn open_settings(&mut self, tx: &mut Tx) {
        self.appearance_open = false;
        self.stop_diagnostics_poller();
        self.diagnostics_open = false;
        self.settings_open = true;
        self.settings_status = None;
        tx.focus_when_shown("Done", true);
    }

    pub(in crate::demo) fn stop_diagnostics_poller(&mut self) {
        if let Some(stop) = self.diagnostics_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    #[cfg(test)]
    pub(in crate::demo) fn start_diagnostics_poller(&mut self) {
        self.stop_diagnostics_poller();
    }

    #[cfg(not(test))]
    pub(in crate::demo) fn start_diagnostics_poller(&mut self) {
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

    pub(in crate::demo) fn toggle_diagnostics_live(&mut self) {
        self.diagnostics_paused = !self.diagnostics_paused;
        if self.diagnostics_paused {
            self.stop_diagnostics_poller();
            self.diagnostics_status = Some("Paused");
        } else {
            self.diagnostics_status = Some("Live (2s)");
            self.start_diagnostics_poller();
        }
    }

    pub(in crate::demo) fn open_diagnostics(&mut self, tx: &mut Tx) {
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

    pub(in crate::demo) fn refresh_diagnostics(&mut self) {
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

    pub(in crate::demo) fn close_diagnostics(&mut self, tx: &mut Tx) {
        self.stop_diagnostics_poller();
        self.diagnostics_open = false;
        self.diagnostics_status = None;
        tx.focus_when_shown("Diagnostics", true);
    }

    pub(in crate::demo) fn close_settings(&mut self, tx: &mut Tx) {
        self.settings_open = false;
        self.settings_status = None;
        tx.focus_when_shown("Settings", true);
    }

    pub(in crate::demo) fn reset_settings(&mut self) {
        self.appearance = Appearance::System;
        self.text_size = TextScale::Default;
        self.density = Density::Comfortable;
        self.sidebar_width = SidebarWidth::Standard;
        self.send_shortcut = SendShortcut::ReturnSends;
        self.settings_status = Some("Settings reset to defaults.");
        self.save_settings();
    }

    pub(in crate::demo) fn step_find(&mut self, forward: bool, tx: &mut Tx) {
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

    pub(in crate::demo) fn cancel_reply(&mut self, tx: &mut Tx) {
        self.reply_to = None;
        if let Some(chat) = self.selected {
            tx.focus(field_key(chat), true);
        }
    }

    pub(in crate::demo) fn on_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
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

    pub(in crate::demo) fn close_appearance(&mut self, tx: &mut Tx) {
        self.appearance_open = false;
        tx.focus("Appearance", true);
    }

    pub(in crate::demo) fn set_appearance(&mut self, appearance: Appearance, tx: &mut Tx) {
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
