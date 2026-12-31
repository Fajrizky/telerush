use super::super::*;
use super::platform::{choose, read_clipboard_image, validate_file_choice};
use super::state::{
    AttachmentView, Inbox, chat_key, field_key, message_key, plain_name, timeline_key, topic_key,
};
use crate::ui::filters::Folder;
use crate::ui::format::MIB;
#[cfg(not(test))]
use rune::Pixels;
use rune::{PopupItem, PopupMenu};
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::{path::PathBuf, sync::Arc};
#[cfg(not(test))]
use telerush_rune::diagnostics;
use telerush_rune::messaging::{
    Preview, ReplyInfo, Request, Transfer, load_image_preview, read_text_preview,
};

impl Login {
    pub(in crate::login) fn inbox(&self) -> Option<&Inbox> {
        match &self.step {
            Step::Ready(i) => Some(i),
            _ => None,
        }
    }

    pub(in crate::login) fn request(&mut self, request: Request) {
        if self.inbox().is_some()
            && !self
                .commands
                .as_ref()
                .is_some_and(|tx| tx.send(Command::Messaging(request)).is_ok())
        {
            self.step = Step::Stopped;
        }
    }

    pub(in crate::login) fn select(&mut self, id: Option<i64>, tx: &mut Tx) {
        self.select_with_jump(id, None, tx);
    }

    pub(in crate::login) fn select_with_jump(
        &mut self,
        id: Option<i64>,
        jump: Option<i64>,
        tx: &mut Tx,
    ) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if let Some(id) = id {
            if !i.snapshot.chats.iter().any(|chat| chat.id == id) {
                return;
            }
            tx.read_anchors("chat-rows", 1, |s: &mut Login, anchors, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.list_anchor = anchors.into_iter().next();
                }
            });
        }
        let mut saved_draft: Option<(i64, i64, String)> = None;
        Self::restore_edit_draft(i);
        if let Some(old) = i.selected {
            let tid = i.snapshot.active_topic.unwrap_or(0);
            let old_server_draft = i
                .snapshot
                .chats
                .iter()
                .find(|c| c.id == old)
                .and_then(|c| c.server_draft.as_deref())
                .map(str::to_owned);
            let draft = std::mem::take(&mut i.draft);
            let txt = draft.text.clone();
            if let Some(tid) = i.snapshot.active_topic {
                if !draft.text.is_empty() {
                    i.topic_drafts.insert((old, tid), draft);
                } else {
                    i.topic_drafts.remove(&(old, tid));
                }
            } else if !draft.text.is_empty() {
                i.drafts.insert(old, draft);
            } else {
                i.drafts.remove(&old);
            }
            if id != Some(old)
                && (tid == 0
                    && old_server_draft.as_deref() != Some(txt.trim())
                    && (!txt.is_empty() || old_server_draft.is_some())
                    || (tid != 0 && !txt.is_empty()))
            {
                saved_draft = Some((old, tid, txt));
            }
        }
        i.last_topic = None;
        i.topic_search = TextEdit::default();
        i.new_topic_open = false;
        i.new_topic_name = TextEdit::default();
        i.selected = id;
        i.account_open = false;
        i.settings_open = false;
        i.settings_notice = None;
        i.diagnostics_open = false;
        i.diagnostics_status = None;
        i.stop_diagnostics_poller();
        i.viewing_attachment = None;
        i.viewer_copied = false;
        i.find_open = false;
        i.find = TextEdit::default();
        i.find_active = 0;
        i.selected_message = None;
        i.highlighted_message = jump;
        i.copied_msg = None;
        i.editing_message = None;
        i.deleting_message = None;
        i.replying_to = None;
        i.confirm_leave = None;
        i.confirm_url = None;
        i.info_open = false;
        i.choosing = None;
        i.clear_file();
        i.error = None;
        i.focus_message = id.is_some();
        if let Some(id) = id {
            i.last_chat = Some(id);
            i.draft = i.drafts.remove(&id).unwrap_or_else(|| {
                let mut edit = TextEdit::default();
                if let Some(sd) = i
                    .snapshot
                    .chats
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| c.server_draft.as_deref())
                {
                    edit.text = sd.to_owned();
                }
                edit
            });
            if i.snapshot.active == Some(id) {
                i.focus_message = false;
                tx.focus(field_key(id), true);
            }
            if let Some((old, tid, text)) = saved_draft {
                self.request(Request::SaveDraft {
                    chat: old,
                    thread_id: tid,
                    text,
                });
            }
            if let Some(message_id) = jump {
                self.request(Request::JumpToMessage {
                    chat: id,
                    message_id,
                });
            } else {
                self.request(Request::Open(id));
            }
        } else {
            if let Some(anchor) = i.list_anchor.take() {
                tx.scroll_to_anchor(anchor);
            }
            if let Some(id) = i.last_chat {
                tx.scroll_into_view(chat_key(id));
                tx.focus_when_shown(chat_key(id), true);
            }
            if let Some((old, tid, text)) = saved_draft {
                self.request(Request::SaveDraft {
                    chat: old,
                    thread_id: tid,
                    text,
                });
            }
            self.request(Request::Close);
        }
    }

    pub(in crate::login) fn jump_to_message(&mut self, chat_id: i64, message_id: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected == Some(chat_id) && i.snapshot.active == Some(chat_id) {
            i.highlighted_message = Some(message_id);
            if i.snapshot.messages.iter().any(|m| m.id == message_id) {
                tx.scroll_into_view(message_key(chat_id, message_id));
                return;
            }
            self.request(Request::JumpToMessage {
                chat: chat_id,
                message_id,
            });
        } else {
            self.select_with_jump(Some(chat_id), Some(message_id), tx);
        }
    }

    pub(in crate::login) fn save_current_draft(i: &mut Inbox, chat: i64) {
        Self::restore_edit_draft(i);
        let draft = std::mem::take(&mut i.draft);
        if let Some(tid) = i.snapshot.active_topic {
            if !draft.text.is_empty() {
                i.topic_drafts.insert((chat, tid), draft);
            } else {
                i.topic_drafts.remove(&(chat, tid));
            }
        } else if !draft.text.is_empty() {
            i.drafts.insert(chat, draft);
        } else {
            i.drafts.remove(&chat);
        }
    }

    pub(in crate::login) fn restore_edit_draft(i: &mut Inbox) {
        if i.editing_message.take().is_some()
            && let Some(draft) = i.edit_draft.take()
        {
            i.draft = draft;
        }
    }

    pub(in crate::login) fn open_topic(&mut self, chat: i64, thread_id: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected != Some(chat) {
            return;
        }
        Self::save_current_draft(i, chat);
        i.last_topic = Some(thread_id);
        i.draft = i
            .topic_drafts
            .remove(&(chat, thread_id))
            .unwrap_or_default();
        i.snapshot.active_topic = Some(thread_id);
        i.snapshot.viewing_all_messages = false;
        i.selected_message = None;
        i.editing_message = None;
        i.deleting_message = None;
        i.replying_to = None;
        i.forwarding = None;
        i.find_open = false;
        i.find = TextEdit::default();
        i.find_active = 0;
        i.confirm_url = None;
        i.error = None;
        tx.focus_when_shown(field_key(chat), true);
        self.request(Request::OpenTopic { chat, thread_id });
    }

    pub(in crate::login) fn submit_new_topic(&mut self, chat: i64, tx: &mut Tx) {
        let name = {
            let Step::Ready(i) = &mut self.step else {
                return;
            };
            if i.selected != Some(chat) || i.new_topic_name.is_composing() {
                return;
            }
            let trimmed = i.new_topic_name.text.trim().to_owned();
            if trimmed.is_empty() {
                return;
            }
            i.new_topic_name.text.clear();
            i.new_topic_open = false;
            trimmed
        };
        tx.focus_when_shown(field_key(chat), true);
        self.request(Request::CreateTopic { chat, name });
    }

    pub(in crate::login) fn open_topic_context_menu(
        &mut self,
        chat: i64,
        tid: i64,
        anchor: rune::PointerPress,
        tx: &mut Tx,
    ) {
        let Some(i) = self.inbox() else {
            return;
        };
        let Some(topic) = i.snapshot.topics.iter().find(|t| t.thread_id == tid) else {
            return;
        };
        let is_pinned = topic.pinned;
        let is_closed = topic.closed;
        let name = plain_name(&topic.name);
        let menu = PopupMenu::new()
            .item(PopupItem::new("open", "Open topic"))
            .item(PopupItem::new(
                "pin",
                if is_pinned {
                    "Unpin topic"
                } else {
                    "Pin topic"
                },
            ))
            .item(PopupItem::new(
                "close",
                if is_closed {
                    "Reopen topic"
                } else {
                    "Close topic"
                },
            ))
            .separator()
            .item(PopupItem::new("copy-name", "Copy topic name"));
        tx.popup_menu(menu, anchor, move |s: &mut Login, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            match action {
                "open" => s.open_topic(chat, tid, tx),
                "pin" => {
                    if let Step::Ready(i) = &mut s.step
                        && let Some(t) = i.snapshot.topics.iter_mut().find(|t| t.thread_id == tid)
                    {
                        t.pinned = !is_pinned;
                    }
                    s.request(Request::ToggleTopicPinned {
                        chat,
                        thread_id: tid,
                        pinned: !is_pinned,
                    });
                }
                "close" => {
                    if let Step::Ready(i) = &mut s.step
                        && let Some(t) = i.snapshot.topics.iter_mut().find(|t| t.thread_id == tid)
                    {
                        t.closed = !is_closed;
                    }
                    s.request(Request::ToggleTopicClosed {
                        chat,
                        thread_id: tid,
                        closed: !is_closed,
                    });
                }
                "copy-name" => tx.copy(name.clone()),
                _ => {}
            }
        });
    }

    pub(in crate::login) fn open_chat_context_menu(
        &mut self,
        id: i64,
        anchor: rune::PointerPress,
        tx: &mut Tx,
    ) {
        let Some(i) = self.inbox() else {
            return;
        };
        let Some(c) = i.snapshot.chats.iter().find(|c| c.id == id) else {
            return;
        };
        let is_forum = c.is_forum;
        let is_pinned = i.is_pinned(c);
        let is_muted = c.muted;
        let is_archived = c.archived;
        let is_unread = c.unread > 0 || c.marked_unread;
        let has_draft = i.has_draft(id);
        let title = plain_name(&c.title);
        let mut menu = PopupMenu::new()
            .item(PopupItem::new(
                "open",
                if is_forum {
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
                "unread",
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
        if has_draft {
            menu = menu.item(PopupItem::new("clear-draft", "Clear draft"));
        }
        menu = menu.item(PopupItem::new("copy-title", "Copy name"));
        tx.popup_menu(menu, anchor, move |s: &mut Login, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            match action {
                "open" => s.select(Some(id), tx),
                "pin" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        let currently = i
                            .snapshot
                            .chats
                            .iter()
                            .find(|c| c.id == id)
                            .is_some_and(|c| i.is_pinned(c));
                        let next = !currently;
                        if next {
                            i.pinned.insert(id);
                            tx.scroll_into_view(chat_key(id));
                        } else {
                            i.pinned.remove(&id);
                        }
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            c.pinned = next;
                        }
                        Some(next)
                    } else {
                        None
                    };
                    if let Some(pinned) = next {
                        s.request(Request::SetPinned { chat: id, pinned });
                    }
                }
                "mute" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            c.muted = !c.muted;
                            Some(c.muted)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(muted) = next {
                        s.request(Request::SetMuted { chat: id, muted });
                    }
                }
                "unread" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            let mark_unread = !(c.unread > 0 || c.marked_unread);
                            c.marked_unread = mark_unread;
                            if !mark_unread {
                                c.unread = 0;
                            }
                            Some(mark_unread)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(unread) = next {
                        s.request(Request::SetUnread { chat: id, unread });
                    }
                }
                "archive" => {
                    let next = if let Step::Ready(i) = &mut s.step {
                        if let Some(c) = i.snapshot.chats.iter_mut().find(|c| c.id == id) {
                            c.archived = !c.archived;
                            Some(c.archived)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(archived) = next {
                        s.request(Request::SetArchived { chat: id, archived });
                    }
                }
                "info" => {
                    if s.inbox().is_some_and(|i| i.selected != Some(id)) {
                        s.select(Some(id), tx);
                    }
                    if let Step::Ready(i) = &mut s.step {
                        i.info_open = true;
                    }
                }
                "clear-draft" => {
                    if let Step::Ready(i) = &mut s.step {
                        if i.selected == Some(id) {
                            i.draft = TextEdit::default();
                        }
                        i.drafts.remove(&id);
                        i.topic_drafts.retain(|(cid, _), _| *cid != id);
                    }
                }
                "copy-title" => tx.copy(title.clone()),
                _ => {}
            }
        });
    }

    pub(in crate::login) fn open_message_context_menu(
        &mut self,
        chat: i64,
        msg_id: i64,
        anchor: rune::PointerPress,
        tx: &mut Tx,
    ) {
        let Some(i) = self.inbox() else {
            return;
        };
        let Some(c) = i.active(chat) else {
            return;
        };
        let Some(m) = i.snapshot.messages.iter().find(|m| m.id == msg_id) else {
            return;
        };
        let closed_topic = i.snapshot.active_topic.is_some_and(|tid| {
            i.snapshot
                .topics
                .iter()
                .any(|t| t.thread_id == tid && t.closed)
        });
        let can_send = c.can_send && !closed_topic;
        let can_edit_delete =
            m.outgoing && !m.pending && !m.failed && !m.text.is_empty() && can_send;
        let copy_text = m.text.to_string();
        let snippet: String = m.text.replace('\n', " ").chars().take(80).collect();
        let reply_info = ReplyInfo {
            message_id: msg_id,
            sender: if m.outgoing {
                "You".into()
            } else {
                plain_name(&m.sender).into()
            },
            snippet: if snippet.is_empty() {
                "Attachment".into()
            } else {
                snippet.into()
            },
        };
        let att_status = m
            .attachment
            .as_ref()
            .map(|a| (a.status, a.size <= 20 * MIB));
        let mut menu = PopupMenu::new();
        if can_send {
            menu = menu.item(PopupItem::new("reply", "Reply"));
        }
        if !copy_text.is_empty() {
            menu = menu.item(PopupItem::new("copy", "Copy text"));
        }
        menu = menu.item(PopupItem::new("forward", "Forward…"));
        if let Some((status, downloadable)) = att_status {
            match status {
                Transfer::Saved => {
                    menu = menu.item(PopupItem::new("view", "View attachment"));
                }
                Transfer::Available if downloadable => {
                    menu = menu.item(PopupItem::new("download", "Download attachment"));
                }
                _ => {}
            }
        }
        if can_edit_delete {
            menu = menu
                .separator()
                .item(PopupItem::new("edit", "Edit"))
                .item(PopupItem::new("delete", "Delete"));
        }
        menu = menu
            .separator()
            .item(PopupItem::new("react:👍", "React 👍"))
            .item(PopupItem::new("react:❤️", "React ❤️"))
            .item(PopupItem::new("react:🔥", "React 🔥"))
            .item(PopupItem::new("react:😂", "React 😂"));
        if menu.entries.is_empty() {
            return;
        }
        let existing_reactions = m.reactions.clone();
        let is_msg_pinned = i
            .snapshot
            .pinned_message
            .as_ref()
            .is_some_and(|p| p.message_id == msg_id);
        menu = menu.item(PopupItem::new(
            "pin-msg",
            if is_msg_pinned {
                "Unpin message"
            } else {
                "Pin message"
            },
        ));
        tx.popup_menu(menu, anchor, move |s: &mut Login, picked, tx| {
            let Some(action) = picked else {
                return;
            };
            if action == "pin-msg" {
                s.request(Request::PinMessage {
                    chat,
                    message_id: msg_id,
                    pin: !is_msg_pinned,
                });
                return;
            }
            if let Some(emoji) = action.strip_prefix("react:") {
                let already_chosen = existing_reactions
                    .iter()
                    .any(|r| r.emoji.as_ref() == emoji && r.chosen);
                s.request(Request::ToggleReaction {
                    chat,
                    message_id: msg_id,
                    emoji: emoji.to_owned(),
                    add: !already_chosen,
                });
                return;
            }
            match action {
                "reply" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.replying_to = Some((chat, reply_info.clone()));
                        Self::restore_edit_draft(i);
                        i.selected_message = None;
                        tx.focus(field_key(chat), true);
                    }
                }
                "copy" => {
                    tx.copy(copy_text.clone());
                    if let Step::Ready(i) = &mut s.step {
                        i.copied_msg = Some((chat, msg_id));
                    }
                }
                "forward" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.forwarding = Some((chat, msg_id, reply_info.snippet.clone()));
                        i.selected_message = None;
                    }
                }
                "edit" => {
                    if let Step::Ready(i) = &mut s.step {
                        if i.editing_message != Some((chat, msg_id)) {
                            Self::restore_edit_draft(i);
                            i.edit_draft = Some(std::mem::take(&mut i.draft));
                        }
                        i.editing_message = Some((chat, msg_id));
                        i.replying_to = None;
                        i.deleting_message = None;
                        i.draft.text = copy_text.clone();
                        tx.focus(field_key(chat), true);
                    }
                }
                "delete" => {
                    if let Step::Ready(i) = &mut s.step {
                        i.deleting_message = Some((chat, msg_id));
                    }
                }
                "view" => s.open_viewer(chat, msg_id, tx),
                "download" if s.inbox().and_then(|i| i.active(chat)).is_some() => {
                    s.request(Request::Download {
                        chat,
                        message: msg_id,
                    });
                }
                _ => {}
            }
        });
    }

    pub(in crate::login) fn close_topic(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected != Some(chat) {
            return;
        }
        Self::save_current_draft(i, chat);
        let prev = i.snapshot.active_topic.or(i.last_topic);
        i.draft = i.drafts.remove(&chat).unwrap_or_default();
        i.snapshot.active_topic = None;
        i.snapshot.viewing_all_messages = false;
        i.selected_message = None;
        i.editing_message = None;
        i.deleting_message = None;
        i.replying_to = None;
        i.forwarding = None;
        i.find_open = false;
        i.find = TextEdit::default();
        i.find_active = 0;
        i.confirm_url = None;
        i.error = None;
        if let Some(tid) = prev {
            tx.focus_when_shown(topic_key(chat, tid), true);
        }
        self.request(Request::CloseTopic(chat));
    }

    pub(in crate::login) fn open_all_messages(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.selected != Some(chat) {
            return;
        }
        Self::save_current_draft(i, chat);
        i.draft = i.drafts.remove(&chat).unwrap_or_default();
        i.snapshot.active_topic = None;
        i.snapshot.viewing_all_messages = true;
        i.selected_message = None;
        i.error = None;
        tx.focus_when_shown(field_key(chat), true);
        self.request(Request::OpenAllMessages(chat));
    }

    pub(in crate::login) fn submit_message(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if !i.active(chat).is_some_and(|c| c.can_send)
            || i.file.is_some()
            || i.draft.is_composing()
            || i.draft.text.trim().is_empty()
        {
            return;
        }
        if i.draft.text.chars().count() > 4096 {
            i.error = Some("Shorten the message to 4,096 characters or fewer.");
            return;
        }
        i.error = None;
        let text = std::mem::take(&mut i.draft).text.clone();
        if let Some((edit_chat, message)) = i.editing_message.take()
            && edit_chat == chat
        {
            i.draft = i.edit_draft.take().unwrap_or_default();
            self.request(Request::Edit {
                chat,
                message,
                text,
            });
        } else if let Some((reply_chat, info)) = i.replying_to.take()
            && reply_chat == chat
        {
            self.request(Request::Reply {
                chat,
                reply_to: info.message_id,
                text,
            });
        } else {
            self.request(Request::Send { chat, text });
        }
        tx.focus(field_key(chat), true);
        tx.scroll_to_bottom_instant(timeline_key(chat));
    }

    pub(in crate::login) fn drop_files(&mut self, chat: i64, paths: &[PathBuf], tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none() || i.file.is_some() {
            return;
        }
        let Some(first) = paths.first() else {
            return;
        };
        match validate_file_choice(first.clone()) {
            Ok(choice) => {
                i.error = None;
                i.set_file(Some(choice));
                tx.focus_when_shown("Cancel", true);
            }
            Err(err) => {
                i.error = Some(err);
            }
        }
    }

    pub(in crate::login) fn cancel_edit(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step
            && let Some((chat, _)) = i.editing_message.take()
        {
            i.draft = i.edit_draft.take().unwrap_or_default();
            tx.focus(field_key(chat), true);
        }
    }

    pub(in crate::login) fn close_url_confirm(&mut self) {
        if let Step::Ready(i) = &mut self.step {
            i.confirm_url = None;
        }
    }

    pub(in crate::login) fn toggle_info(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.info_open = !i.info_open;
            if i.info_open {
                tx.focus_when_shown("Close info", true);
            } else {
                tx.focus("Info", true);
            }
        }
    }

    pub(in crate::login) fn close_info(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.info_open = false;
            tx.focus("Info", true);
        }
    }

    pub(in crate::login) fn pick(&mut self, chat: i64) {
        let Some(handle) = self.picker.clone() else {
            return;
        };
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none() || i.choosing.is_some() || i.file.is_some() {
            return;
        }
        i.error = None;
        let token = Arc::new(());
        i.choosing = Some(token.clone());
        std::thread::spawn(move || {
            let result = choose();
            handle.update(move |s, tx| {
                let Step::Ready(i) = &mut s.step else { return };
                if !i.choosing.as_ref().is_some_and(|t| Arc::ptr_eq(t, &token)) {
                    return;
                }
                i.choosing = None;
                if i.active(chat).is_none() {
                    return;
                }
                match result {
                    Ok(file) => i.set_file(file),
                    Err(message) => i.error = Some(message),
                }
                tx.focus(if i.file.is_some() { "Cancel" } else { "Attach" }, true);
            });
        });
    }

    pub(in crate::login) fn cancel_file(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.clear_file();
            tx.focus("Attach", true);
        }
    }

    pub(in crate::login) fn close_account(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.account_open = false;
            tx.focus("Account", true);
        }
    }

    pub(in crate::login) fn shortcut_search(&mut self, tx: &mut Tx) {
        let should_close =
            matches!(&self.step, Step::Ready(i) if i.narrow.get() && i.selected.is_some());
        if should_close {
            self.select(None, tx);
            tx.focus_when_shown("search-chats", true);
        } else if matches!(self.step, Step::Ready(_)) {
            tx.focus("search-chats", true);
        }
    }

    pub(in crate::login) fn shortcut_folder(&mut self, idx: usize, tx: &mut Tx) {
        let Some(folder) = Folder::from_index(idx) else {
            return;
        };
        if let Step::Ready(i) = &mut self.step {
            i.folder = folder;
            i.settings_open = false;
            i.diagnostics_open = false;
            if i.narrow.get() && i.selected.is_some() {
                self.select(None, tx);
            }
        }
        if folder == Folder::Archived {
            self.request(Request::LoadArchive);
        }
    }

    pub(in crate::login) fn shortcut_step_chat(&mut self, delta: isize, tx: &mut Tx) {
        let target_id = {
            let Some(i) = self.inbox() else { return };
            let filtered = i.filtered_chat_indices();
            if filtered.is_empty() {
                return;
            }
            let current_pos = i.selected.and_then(|sel| {
                filtered
                    .iter()
                    .position(|&idx| i.snapshot.chats[idx].id == sel)
            });
            let next_pos = match current_pos {
                Some(pos) => {
                    (pos as isize + delta).clamp(0, (filtered.len() - 1) as isize) as usize
                }
                None if delta >= 0 => 0,
                None => filtered.len() - 1,
            };
            i.snapshot.chats[filtered[next_pos]].id
        };
        self.select(Some(target_id), tx);
    }

    pub(in crate::login) fn shortcut_find(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step
            && !i.settings_open
            && let Some(id) = i.selected
            && i.active(id).is_some()
        {
            i.find_open = true;
            tx.focus_when_shown("find-in-chat", true);
        }
    }

    pub(in crate::login) fn shortcut_settings(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.settings_open = true;
            i.settings_notice = None;
            i.diagnostics_open = false;
            i.stop_diagnostics_poller();
            i.viewing_attachment = None;
            i.account_open = false;
            tx.focus_when_shown("Done", true);
        }
    }

    fn start_diagnostics_poller(&mut self) {
        let Some(handle) = self.picker.clone() else {
            return;
        };
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        i.stop_diagnostics_poller();
        if !i.diagnostics_open || i.diagnostics_paused {
            return;
        }
        #[cfg(not(test))]
        {
            let stop = Arc::new(AtomicBool::new(false));
            i.diagnostics_stop = Some(Arc::clone(&stop));
            let pid = i.diagnostics.pid();
            let need_ram = !i.diagnostics.sys_loaded();
            let initial_fp = i.diagnostics.latest().and_then(|s| s.footprint_bytes);
            std::thread::spawn(move || {
                let mut tick: u64 = 0;
                let mut last_fp = initial_fp;
                while !stop.load(Ordering::Relaxed) {
                    let include_fp = diagnostics::should_probe_footprint(tick);
                    let include_disk = diagnostics::should_probe_disk(tick);
                    let include_ram = tick == 0 && need_ram;
                    let res = diagnostics::probe_staggered(
                        pid,
                        include_fp,
                        include_disk,
                        include_ram,
                        last_fp,
                    );
                    if let Some(fp) = res.sample.and_then(|s| s.footprint_bytes) {
                        last_fp = Some(fp);
                    }
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    handle.update(move |s, _| {
                        if let Step::Ready(i) = &mut s.step
                            && i.diagnostics_open
                            && !i.diagnostics_paused
                        {
                            i.diagnostics.apply_probe(res);
                        }
                    });
                    tick = tick.wrapping_add(1);
                    for _ in 0..10 {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            });
        }
        #[cfg(test)]
        {
            let _ = handle;
        }
    }

    fn spawn_diagnostics_refresh(&self) {
        #[cfg(not(test))]
        {
            let Some(handle) = self.picker.clone() else {
                return;
            };
            let Step::Ready(i) = &self.step else {
                return;
            };
            let pid = i.diagnostics.pid();
            let need_ram = !i.diagnostics.sys_loaded();
            let last_fp = i.diagnostics.latest().and_then(|s| s.footprint_bytes);
            std::thread::spawn(move || {
                let res = diagnostics::probe_staggered(pid, true, true, need_ram, last_fp);
                handle.update(move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && i.diagnostics_open
                    {
                        i.diagnostics.apply_probe(res);
                    }
                });
            });
        }
    }

    pub(in crate::login) fn toggle_diagnostics(&mut self, tx: &mut Tx) {
        let (opened, paused) = if let Step::Ready(i) = &mut self.step {
            i.diagnostics_open = !i.diagnostics_open;
            if i.diagnostics_open {
                i.settings_open = false;
                i.viewing_attachment = None;
                i.account_open = false;
                i.diagnostics_status = Some(if i.diagnostics_paused {
                    "Live updates paused."
                } else {
                    "Diagnostics updated."
                });
                tx.focus_when_shown("Close diagnostics", true);
                (true, i.diagnostics_paused)
            } else {
                i.diagnostics_status = None;
                i.stop_diagnostics_poller();
                tx.focus_when_shown("Diagnostics", true);
                (false, false)
            }
        } else {
            return;
        };
        if opened {
            if paused {
                self.spawn_diagnostics_refresh();
            } else {
                self.start_diagnostics_poller();
            }
        }
    }

    pub(in crate::login) fn toggle_diagnostics_live(&mut self) {
        let resume = if let Step::Ready(i) = &mut self.step {
            i.diagnostics_paused = !i.diagnostics_paused;
            if i.diagnostics_paused {
                i.stop_diagnostics_poller();
                i.diagnostics_status = Some("Live updates paused.");
                false
            } else {
                i.diagnostics_status = Some("Live updates resumed.");
                true
            }
        } else {
            return;
        };
        if resume {
            self.start_diagnostics_poller();
        }
    }

    pub(in crate::login) fn close_diagnostics(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.diagnostics_open = false;
            i.diagnostics_status = None;
            i.stop_diagnostics_poller();
            tx.focus_when_shown("Diagnostics", true);
        }
    }

    pub(in crate::login) fn refresh_diagnostics(&mut self) {
        if let Step::Ready(i) = &mut self.step {
            i.diagnostics_status = Some("Diagnostics updated.");
        }
        self.spawn_diagnostics_refresh();
    }

    pub(in crate::login) fn queue_photo_thumbnails(&mut self) {
        #[cfg(not(test))]
        {
            const MAX_CONCURRENT_THUMBS: usize = 4;
            let Some(handle) = self.picker.clone() else {
                return;
            };
            let Step::Ready(i) = &mut self.step else {
                return;
            };
            let mut to_load = Vec::new();
            for m in &i.snapshot.messages {
                if i.thumb_pending.len() + to_load.len() >= MAX_CONCURRENT_THUMBS {
                    break;
                }
                if i.thumbnails.len() + i.thumb_pending.len() + to_load.len() >= 64 {
                    break;
                }
                let Some(a) = &m.attachment else {
                    continue;
                };
                let is_img = a.label.as_ref() == "Photo"
                    || a.mime_type
                        .as_deref()
                        .is_some_and(|mt| mt.starts_with("image/"));
                if !is_img {
                    continue;
                }
                let Some(path) = a.saved_path.as_ref().or(a.local_path.as_ref()) else {
                    continue;
                };
                if i.thumbnails.contains_key(path) || i.thumb_pending.contains(path) {
                    continue;
                }
                i.thumb_pending.insert(path.clone());
                to_load.push(path.clone());
            }
            for path in to_load {
                let handle = handle.clone();
                std::thread::spawn(move || {
                    let loaded = load_image_preview(&path, 320);
                    handle.update(move |s, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.thumb_pending.remove(&path);
                            if let Some((w, h, rgba)) = loaded
                                && i.thumbnails.len() < 64
                            {
                                i.thumbnails
                                    .insert(path, (w, h, Pixels::from_rgba(w, h, rgba)));
                            }
                        }
                        s.queue_photo_thumbnails();
                    });
                });
            }
        }
    }

    pub(in crate::login) fn open_viewer(&mut self, chat: i64, message_id: i64, tx: &mut Tx) {
        #[cfg(not(test))]
        let handle = self.picker.clone();
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none() {
            return;
        }
        let Some(m) = i.snapshot.messages.iter().find(|m| m.id == message_id) else {
            return;
        };
        let Some(file) = &m.attachment else {
            return;
        };
        let is_image = file.label.as_ref() == "Photo"
            || file
                .mime_type
                .as_deref()
                .is_some_and(|mt| mt.starts_with("image/"));
        let opener_key = format!("view-{chat}-{message_id}");
        let source_path = file.saved_path.clone().or_else(|| file.local_path.clone());
        let mut async_image: Option<PathBuf> = None;
        let preview = match source_path.as_deref() {
            Some(path) if is_image => {
                #[cfg(not(test))]
                let use_async = handle.is_some();
                #[cfg(test)]
                let use_async = false;
                if use_async {
                    async_image = Some(path.to_path_buf());
                    Preview::Loading
                } else {
                    match load_image_preview(path, 800) {
                        Some((width, height, rgba)) => Preview::Image {
                            width,
                            height,
                            rgba,
                        },
                        None => Preview::Unreadable,
                    }
                }
            }
            Some(path) => read_text_preview(path),
            None => Preview::Unreadable,
        };
        i.viewing_attachment = Some(AttachmentView {
            opener_key: opener_key.clone(),
            label: file.label.clone(),
            file_name: file.file_name.clone(),
            mime_type: file.mime_type.clone(),
            size: file.size,
            dimensions: file.dimensions,
            saved_path: source_path,
            preview,
        });
        i.viewer_copied = false;
        tx.focus_when_shown("Close viewer", true);
        #[cfg(not(test))]
        if let (Some(handle), Some(path)) = (handle, async_image) {
            std::thread::spawn(move || {
                let decoded = match load_image_preview(&path, 800) {
                    Some((width, height, rgba)) => Preview::Image {
                        width,
                        height,
                        rgba,
                    },
                    None => Preview::Unreadable,
                };
                handle.update(move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && let Some(view) = &mut i.viewing_attachment
                        && view.opener_key == opener_key
                    {
                        view.preview = decoded;
                    }
                });
            });
        }
        #[cfg(test)]
        let _ = async_image;
    }

    pub(in crate::login) fn close_viewer(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step
            && let Some(view) = i.viewing_attachment.take()
        {
            i.viewer_copied = false;
            tx.focus_when_shown(view.opener_key, true);
        }
    }

    pub(in crate::login) fn close_settings(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.settings_open = false;
            i.settings_notice = None;
            tx.focus_when_shown("Settings", true);
        }
    }

    pub(in crate::login) fn toggle_find(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.find_open = !i.find_open;
            if i.find_open {
                tx.focus_when_shown("find-in-chat", true);
            } else {
                i.find_active = 0;
                tx.focus("Find", true);
            }
        }
    }

    pub(in crate::login) fn close_find(&mut self, tx: &mut Tx) {
        if let Step::Ready(i) = &mut self.step {
            i.find_open = false;
            i.find_active = 0;
            tx.focus("Find", true);
        }
    }

    pub(in crate::login) fn step_find(&mut self, chat: i64, forward: bool, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        let matches = i.find_matches(chat);
        if matches.is_empty() {
            i.find_active = 0;
            return;
        }
        let len = matches.len();
        let cur = i.find_active % len;
        let next = if forward {
            (cur + 1) % len
        } else {
            (cur + len - 1) % len
        };
        i.find_active = next;
        tx.scroll_into_view(message_key(chat, matches[next]));
    }

    pub(in crate::login) fn shortcut_paste_image(&mut self, tx: &mut Tx) {
        let chat = self.inbox().and_then(|i| i.selected);
        if let Some(id) = chat {
            self.paste_image_from_clipboard(id, tx);
        }
    }

    pub(in crate::login) fn paste_image_from_clipboard(&mut self, chat: i64, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        if i.active(chat).is_none_or(|c| !c.can_photo) {
            i.error = Some("This chat doesn’t allow photos.");
            return;
        }
        match read_clipboard_image() {
            Ok(choice) => {
                i.error = None;
                i.set_file(Some(choice));
                tx.focus_when_shown("Send photo", true);
            }
            Err(note) => {
                i.error = Some(note);
            }
        }
    }

    pub(in crate::login) fn attach(&mut self, chat: i64, photo: bool, tx: &mut Tx) {
        let Step::Ready(i) = &mut self.step else {
            return;
        };
        let Some(c) = i.active(chat) else { return };
        if !(if photo {
            c.can_photo && i.file.as_ref().is_some_and(|f| f.photo)
        } else {
            c.can_document
        }) {
            return;
        }
        let Some(file) = i.file.take() else { return };
        let caption = std::mem::take(&mut i.draft.text);
        i.draft = TextEdit::default();
        self.request(Request::Attach {
            chat,
            path: file.path,
            photo,
            caption,
        });
        tx.focus("Attach", true);
    }

    pub(in crate::login) fn read_visible(&mut self, chat: i64, tx: &mut Tx) {
        // Mounted rows include overscan. Ask the last committed viewport
        // instead, and intersect with the current incoming messages.
        tx.read_anchors("message-rows", 300, move |s: &mut Login, anchors, _| {
            let Step::Ready(i) = &mut s.step else {
                return;
            };
            if i.active(chat).is_none() {
                return;
            }
            let ids: Vec<_> = i
                .snapshot
                .messages
                .iter()
                .filter(|m| {
                    let key = message_key(chat, m.id);
                    !m.outgoing
                        && !m.pending
                        && !m.failed
                        && m.id > 0
                        && anchors.iter().any(|a| a.key == key)
                })
                .map(|m| m.id)
                .collect();
            if !ids.is_empty() {
                s.request(Request::Read { chat, ids });
            }
        });
    }
}
