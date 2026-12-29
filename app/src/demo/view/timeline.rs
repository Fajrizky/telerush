use super::super::fixtures::*;
use super::super::state::*;
use super::Style;
use crate::ui::format::format_bytes;
use crate::ui::rich_text::{InlineSpan, RichBlock, parse_rich_blocks};
use rune::{
    Color, El, Key, Link, LinkPaint, LiveRegion, ScrollSpec, Span, TextStyle, Tx, auto_grow, col,
    rich, row, text, text_input,
};
use telerush_fixtures::{MAX_WINDOW, MESSAGES_PER_CHAT as HISTORY};
use telerush_rune::icons::{self, IconKind};
use telerush_rune::settings::SendShortcut;

impl Style {
    pub(super) fn render_rich_body(self, index: usize, body: &str) -> El {
        let sel = self.selection_fill();
        let blocks = parse_rich_blocks(body);
        if blocks.len() == 1
            && let RichBlock::Paragraph(spans) = &blocks[0]
            && spans.len() == 1
            && let InlineSpan::Plain(t) = &spans[0]
        {
            return self
                .msg_text(t, self.ink)
                .key("body")
                .shrink()
                .wrap_anywhere()
                .selectable(true)
                .selection_color(sel);
        }
        let mut container = col().key("body").gap(6.0).shrink();
        for (bi, block) in blocks.into_iter().enumerate() {
            match block {
                RichBlock::CodeBlock(code) => {
                    container = container.child(
                        col()
                            .key(format!("code-block-{index}-{bi}"))
                            .shrink()
                            .px(10.0)
                            .py(8.0)
                            .radius(8.0)
                            .fill(Color::srgb(self.paper))
                            .border(1.0, Color::srgb(self.divider))
                            .child(
                                self.mono_text(code, self.ink)
                                    .shrink()
                                    .wrap_anywhere()
                                    .selectable(true)
                                    .selection_color(sel),
                            ),
                    );
                }
                RichBlock::Paragraph(spans) => {
                    let mut content = String::new();
                    let mut spans_vec = Vec::new();
                    let mut links = Vec::new();
                    for (si, span) in spans.into_iter().enumerate() {
                        match span {
                            InlineSpan::Plain(p) => content.push_str(&p),
                            InlineSpan::Code(c) => {
                                let start = content.len();
                                content.push_str(&c);
                                let end = content.len();
                                spans_vec.push(
                                    Span::new(start, end)
                                        .mono()
                                        .size(13.0 * self.scale)
                                        .bg(Color::srgb(self.paper), 3.0),
                                );
                            }
                            InlineSpan::Link(url) => {
                                let start = content.len();
                                content.push_str(&url);
                                let end = content.len();
                                let link_id = format!("link-{index}-{bi}-{si}");
                                spans_vec.push(
                                    Span::new(start, end)
                                        .color(Color::srgb(self.teal))
                                        .weight(500.0),
                                );
                                links.push((start..end, link_id, url));
                            }
                        }
                    }
                    let mut p = if spans_vec.is_empty() {
                        text(content)
                    } else {
                        rich(content, spans_vec)
                    }
                    .font(TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale))
                    .color(Color::srgb(self.ink))
                    .selectable(true)
                    .selection_color(sel)
                    .wrap_anywhere()
                    .shrink();
                    if !links.is_empty() {
                        let mut url_map = Vec::with_capacity(links.len());
                        for (range, link_id, url) in links {
                            p = p.link(
                                Link::new(range, link_id.clone())
                                    .href(url.clone())
                                    .label(format!("Open link {url}"))
                                    .hover(
                                        LinkPaint::new()
                                            .underline(Color::srgb(self.teal))
                                            .bg(Color::srgb(self.teal).alpha(0.10)),
                                    )
                                    .focused(LinkPaint::new().ring(Color::srgb(self.teal), 2.0)),
                            );
                            url_map.push((link_id, url));
                        }
                        p = p.on_link(move |s: &mut State, id, tx| {
                            if let Some((_, url)) = url_map.iter().find(|(k, _)| k == id) {
                                s.open_link_confirm(url.clone(), id.to_owned(), tx);
                            }
                        });
                    }
                    container = container.child(p);
                }
            }
        }
        container
    }

    pub(super) fn bubble(
        self,
        s: &State,
        chat: usize,
        start: usize,
        end: usize,
        index: usize,
        active_match: Option<usize>,
    ) -> El {
        if s.deleted_messages.contains(&(chat, index)) {
            return col().w_full();
        }
        let mine = is_outgoing(index);
        let day = msg_day_offset(index);
        let show_date_divider = index == start || msg_day_offset(index - 1) != day;
        let same = index > start && is_outgoing(index - 1) == mine && !show_date_divider;
        let (body, quote) = message_body_and_quote(s, chat, index);
        let attachment = if index < HISTORY {
            fixture_attachment(chat, index)
        } else {
            s.sent[&chat][index - HISTORY].attachment.clone()
        };
        let sender = if mine {
            "You".to_owned()
        } else {
            chat_title_for(s, chat)
        };
        let time_str = msg_time(index);
        let edited =
            (index < HISTORY && index % 11 == 4) || s.edited_overrides.contains_key(&(chat, index));
        let status = if mine {
            if index >= HISTORY {
                Some("Local")
            } else if index < HISTORY - 2 {
                Some("✓✓ Read")
            } else {
                Some("✓ Sent")
            }
        } else {
            None
        };
        let mut footer_parts = Vec::new();
        if edited {
            footer_parts.push("Edited");
        }
        footer_parts.push(&time_str);
        if let Some(st) = status {
            footer_parts.push(st);
        }
        let footer_label = footer_parts.join(" · ");
        let is_active_match = active_match == Some(index);
        let is_selected = s.selected_message == Some(index);
        let (pad_x, pad_y) = s.density.bubble_padding();
        let mut item = col()
            .key(format!("bubble-{index}"))
            .role("button")
            .label(format!("{sender}: {body}, {footer_label}"))
            .a11y_selected(is_selected)
            .max_w(MAX_BUBBLE_WIDTH * self.scale)
            .shrink()
            .px(pad_x)
            .py(pad_y)
            .gap(4.0)
            .radius(14.0)
            .fill(Color::srgb(if mine { self.selected } else { self.side }))
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State| {
                s.selected_message = if s.selected_message == Some(index) {
                    None
                } else {
                    Some(index)
                };
            })
            .on_secondary_press(move |s: &mut State, p, tx: &mut Tx| {
                s.open_message_context_menu(chat, index, p, tx);
            });
        if is_selected {
            item = item.on_escape(|s: &mut State, _| s.selected_message = None);
        }
        if is_active_match {
            item = item.border(2.0, Color::srgb(self.teal));
        } else if !mine {
            item = item.border(1.0, Color::srgb(self.divider));
        }
        if !same {
            item = item.child(
                self.meta_text(&sender, if mine { self.teal } else { self.muted })
                    .font(TextStyle::new(13.0 * self.scale, 600.0).lh(18.0 * self.scale))
                    .key("sender")
                    .selectable(true)
                    .selection_color(self.selection_fill()),
            );
        }
        if let Some(q) = quote {
            item = item.child(
                row()
                    .key("quoted-reply")
                    .gap(8.0)
                    .center_y()
                    .child(
                        col()
                            .w(2.0)
                            .h(16.0 * self.scale)
                            .fill(Color::srgb(self.teal)),
                    )
                    .child(
                        self.meta_text(format!("{}: {}", q.sender, q.snippet), self.muted)
                            .shrink()
                            .wrap_anywhere()
                            .selectable(true)
                            .selection_color(self.selection_fill()),
                    ),
            );
        }
        if !body.is_empty() {
            item = item.child(self.render_rich_body(index, &body));
        }
        if let Some(att) = attachment {
            let mut att_meta = vec![att.mime_type.clone(), format_bytes(att.size as u64)];
            if let Some((w, h)) = att.dimensions {
                att_meta.push(format!("{w}×{h}"));
            }
            let view_key = format!("view-attachment-{index}");
            let view_key_cb = view_key.clone();
            let att_for_cb = att.clone();
            item = item.child(
                row()
                    .key(format!("attachment-{index}"))
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(8.0)
                    .fill(Color::srgb(self.paper))
                    .border(1.0, Color::srgb(self.divider))
                    .child(
                        col()
                            .shrink()
                            .gap(1.0)
                            .child(
                                self.name_text(att.file_name, self.ink)
                                    .selectable(true)
                                    .selection_color(self.selection_fill()),
                            )
                            .child(
                                self.small_meta_text(att_meta.join(" · "), self.muted)
                                    .selectable(true)
                                    .selection_color(self.selection_fill()),
                            ),
                    )
                    .child(
                        self.icon_button(
                            "view-attachment",
                            "View attachment",
                            IconKind::View,
                            true,
                            false,
                            false,
                            move |s, tx| {
                                s.open_viewer(att_for_cb.clone(), view_key_cb.clone(), tx);
                            },
                        )
                        .key(view_key),
                    ),
            );
        }
        item = item.child(
            row().w_full().justify_end().child(
                self.small_meta_text(footer_label, self.muted)
                    .key("msg-meta"),
            ),
        );
        let mut stack = col()
            .gap(4.0)
            .max_w(MAX_BUBBLE_WIDTH * self.scale)
            .shrink()
            .child(item);
        if mine {
            stack = stack.items_end();
        }
        if is_selected {
            let reply_sender = sender.clone();
            let reply_snippet = make_snippet(&body);
            let copy_body = body.clone();
            let edit_body = body.clone();
            let copied = s.copied_index == Some(index);
            let confirming_delete = s.confirm_delete == Some(index);
            let mut bubble_actions = row()
                .key(format!("actions-{index}"))
                .gap(4.0)
                .flex_wrap()
                .center_y()
                .child(
                    self.icon_button(
                        "reply-action",
                        "Reply",
                        IconKind::Reply,
                        true,
                        false,
                        false,
                        move |s: &mut State, tx: &mut Tx| {
                            s.reply_to = Some(ReplyQuote {
                                sender: reply_sender.clone(),
                                snippet: reply_snippet.clone(),
                            });
                            s.selected_message = None;
                            tx.focus(field_key(chat), true);
                        },
                    )
                    .key(format!("reply-{index}")),
                )
                .child(
                    self.icon_button(
                        "copy-action",
                        "Copy message",
                        IconKind::Copy,
                        true,
                        false,
                        false,
                        move |s: &mut State, tx: &mut Tx| {
                            tx.copy(copy_body.clone());
                            s.copied_index = Some(index);
                        },
                    )
                    .key(format!("copy-{index}")),
                );
            if mine {
                bubble_actions = bubble_actions.child(
                    self.icon_button(
                        "edit-action",
                        "Edit message",
                        IconKind::Edit,
                        true,
                        false,
                        false,
                        move |s: &mut State, tx: &mut Tx| {
                            s.start_edit(index, edit_body.clone(), tx);
                        },
                    )
                    .key(format!("edit-{index}")),
                );
                if confirming_delete {
                    bubble_actions = bubble_actions
                        .child(self.meta_text("Delete this message?", self.ink))
                        .child(
                            self.button("Delete", true, true, move |s, _| {
                                s.confirm_delete_message(index);
                            })
                            .key(format!("confirm-delete-{index}")),
                        )
                        .child(
                            self.button("Cancel", true, false, |s, _| {
                                s.confirm_delete = None;
                            })
                            .key(format!("cancel-delete-{index}")),
                        );
                } else {
                    bubble_actions = bubble_actions.child(
                        self.icon_button(
                            "delete-action",
                            "Delete message",
                            IconKind::Delete,
                            true,
                            false,
                            false,
                            move |s: &mut State, _| {
                                s.confirm_delete = Some(index);
                            },
                        )
                        .key(format!("delete-{index}")),
                    );
                }
            }
            if copied {
                bubble_actions = bubble_actions.child(
                    self.meta_text("Copied", self.teal)
                        .key("copied-status")
                        .live_region(LiveRegion::Polite),
                );
            }
            stack = stack.child(bubble_actions);
        }
        let line = row().w_full();
        let line = if mine { line.justify_end() } else { line };
        let mut row_col = col().w_full().px(16.0);
        if show_date_divider {
            row_col = row_col.child(
                row()
                    .key(format!("date-divider-{day}"))
                    .w_full()
                    .py(10.0)
                    .gap(10.0)
                    .center_y()
                    .child(row().grow(1.0).h(1.0).fill(Color::srgb(self.divider)))
                    .child(self.small_meta_text(format_demo_date(day), self.muted))
                    .child(row().grow(1.0).h(1.0).fill(Color::srgb(self.divider))),
            );
        }
        row_col
            .pt(if index == start && !show_date_divider {
                12.0
            } else if show_date_divider {
                0.0
            } else if same {
                4.0
            } else {
                s.density.speaker_gap()
            })
            .pb(if index + 1 == end { 12.0 } else { 0.0 })
            .child(line.child(stack))
    }

    pub(super) fn composer(self, s: &State, chat: usize, conv_width: f32) -> El {
        let closed_topic = demo_is_community(chat)
            && s.active_demo_topic
                .is_some_and(|tid| DEMO_TOPICS.iter().any(|t| t.id == tid && t.closed));
        if demo_is_channel(chat) || closed_topic {
            let notice = if closed_topic {
                "This topic is closed."
            } else {
                "Broadcast channel — read only."
            };
            return col().key("reply").w_full().child(self.h_divider()).child(
                row().key("composer").w_full().px(16.0).py(12.0).child(
                    self.meta_text(notice, self.muted)
                        .key("read-only")
                        .shrink()
                        .wrap_anywhere(),
                ),
            );
        }
        let stacked = conv_width < COMPOSER_STACK_WIDTH * self.scale;
        let draft_chars = s.draft.text.chars().count();
        let placeholder = if s.send_shortcut == SendShortcut::CmdReturnSends {
            "Message (Cmd+Return to send)"
        } else {
            "Message"
        };
        let field = text_input(
            &s.draft,
            TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale),
        )
        .key(field_key(chat))
        .label("Message")
        .placeholder(placeholder, Color::srgb(self.muted))
        .color(Color::srgb(self.ink))
        .w_full()
        .wrap()
        .on_edit(|s: &mut State| &mut s.draft)
        .on_key_preview(|s: &mut State, key, tx| {
            if matches!(key.key, Key::Escape) && s.editing_message.is_some() {
                s.cancel_edit(tx);
                return true;
            }
            if matches!(key.key, Key::Escape) && s.reply_to.is_some() {
                s.cancel_reply(tx);
                return true;
            }
            if matches!(key.key, Key::Enter)
                && !s.draft.is_composing()
                && s.send_shortcut == SendShortcut::CmdReturnSends
                && key.mods.cmd
            {
                s.send(tx);
                return true;
            }
            false
        })
        .on_submit(|s: &mut State, tx| {
            if s.send_shortcut == SendShortcut::CmdReturnSends {
                if !s.draft.is_composing() {
                    s.draft.insert("\n");
                }
            } else {
                s.send(tx);
            }
        });
        let input = col()
            .key("input")
            .shrink()
            .padding(11.0)
            .min_h(44.0)
            .radius(8.0)
            .fill(Color::srgb(self.side))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(auto_grow(field, 1, 5));
        let can_send = !s.draft.text.trim().is_empty() || s.pending_attachment.is_some();
        let send = self.icon_button(
            "Send",
            "Send",
            IconKind::Send,
            can_send,
            true,
            false,
            State::send,
        );
        let attach = self.icon_button(
            "Attach",
            "Attach",
            IconKind::Attach,
            true,
            false,
            false,
            |s, _| s.attach_sample(),
        );
        let mut actions = row().key("composer-actions").gap(8.0).center_y();
        if draft_chars >= CHAR_COUNTER_THRESHOLD {
            actions = actions.child(
                self.tabular_meta_text(format!("{draft_chars} / 4,096"), self.muted)
                    .key("char-counter")
                    .live_region(LiveRegion::Polite),
            );
        }
        actions = actions.child(attach).child(send);
        let bar = if stacked { col() } else { row().center_y() }
            .key("composer")
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(8.0)
            .child(if stacked {
                input.w_full()
            } else {
                input.grow(1.0)
            })
            .child(actions);
        let mut wrapper = col().key("reply").w_full().child(self.h_divider());
        if s.page > 0 {
            wrapper = wrapper.child(
                row()
                    .key("jump-to-latest-bar")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .justify_end()
                    .child(
                        row()
                            .key("Jump to latest")
                            .role("button")
                            .label("Jump to latest")
                            .min_h(44.0)
                            .min_w(44.0)
                            .px(10.0)
                            .gap(6.0)
                            .center()
                            .radius(8.0)
                            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                            .focusable(true)
                            .tab_always(true)
                            .press_on_return()
                            .hover(Color::srgb(self.ink).alpha(0.08))
                            .on_press(move |s: &mut State, tx: &mut Tx| {
                                s.page = 0;
                                s.reset_find();
                                tx.scroll_to_bottom_instant(timeline_key(chat));
                            })
                            .child(icons::render(
                                IconKind::Latest,
                                16.0 * self.scale.min(1.3),
                                Color::srgb(self.ink),
                            ))
                            .child(self.name_text("Latest", self.ink)),
                    ),
            );
        }
        if let Some(err) = s.drop_error {
            wrapper = wrapper.child(
                self.meta_text(err, self.ink)
                    .key("drop-error")
                    .px(16.0)
                    .pt(6.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        if s.editing_message.is_some() {
            wrapper = wrapper.child(
                row()
                    .key("editing-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .on_escape(State::cancel_edit)
                    .child(self.meta_text("Editing message", self.teal))
                    .child(self.icon_button(
                        "Cancel edit",
                        "Cancel edit",
                        IconKind::Close,
                        true,
                        false,
                        false,
                        State::cancel_edit,
                    )),
            );
        }
        if let Some(att) = &s.pending_attachment {
            wrapper = wrapper.child(
                row()
                    .key("pending-attachment-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .child(
                        self.meta_text(
                            format!(
                                "Attached: {} ({})",
                                att.file_name,
                                format_bytes(att.size as u64)
                            ),
                            self.muted,
                        )
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                    )
                    .child(
                        self.button("Remove", true, false, |s, _| s.pending_attachment = None)
                            .key("Remove attachment"),
                    ),
            );
        }
        if let Some(q) = &s.reply_to {
            wrapper = wrapper.child(
                row()
                    .key("reply-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .on_escape(State::cancel_reply)
                    .child(
                        self.meta_text(
                            format!("Replying to {}: {}", q.sender, q.snippet),
                            self.muted,
                        )
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                    )
                    .child(self.icon_button(
                        "Cancel reply",
                        "Cancel reply",
                        IconKind::Close,
                        true,
                        false,
                        false,
                        State::cancel_reply,
                    )),
            );
        }
        if let Some(err) = s.composer_error {
            wrapper = wrapper.child(
                self.meta_text(err, self.ink)
                    .key("composer-error")
                    .px(16.0)
                    .pt(8.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        wrapper.child(bar)
    }

    pub(super) fn conversation(self, s: &State, narrow: bool, conv_width: f32) -> El {
        let pane = col().key("conversation").grow(1.0).shrink().h_full();
        let Some(chat) = s.selected else {
            return pane
                .center()
                .child(
                    self.meta_text(EMPTY_SELECTION, self.muted)
                        .key("choose")
                        .padding(16.0),
                )
                .child(self.meta_text(DEMO_NOTICE, self.muted).key("demo-notice"));
        };
        if demo_is_community(chat) && s.active_demo_topic.is_none() && !s.demo_viewing_all {
            let mut header = row()
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(8.0)
                .flex_wrap()
                .center_y();
            if narrow {
                header = header.child(self.button("Chats", true, false, |s, tx| {
                    s.select_chat(None, tx);
                }));
            }
            header = header
                .child(
                    self.name_text(chat_title_for(s, chat), self.ink)
                        .key("title")
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                )
                .child(self.button("All messages", true, false, |s, tx| {
                    s.demo_viewing_all = true;
                    s.active_demo_topic = None;
                    tx.focus_when_shown(field_key(DEMO_COMMUNITY_CHAT), true);
                }));
            let mut topics_col = col()
                .key("topics-list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .px(12.0)
                .py(8.0)
                .gap(4.0);
            for t in &DEMO_TOPICS {
                let tid = t.id;
                let mut line1 = row().w_full().gap(6.0).center_y().child(
                    self.name_text(t.name, self.ink)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                );
                if t.is_general {
                    line1 = line1.child(self.small_meta_text("General", self.muted));
                }
                if t.closed {
                    line1 = line1.child(self.small_meta_text("Closed", self.muted));
                }
                let mut line2 = row().w_full().gap(6.0).center_y().child(
                    self.meta_text(t.preview, self.muted)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                );
                if t.unread > 0 {
                    line2 = line2.child(
                        row()
                            .px(6.0)
                            .min_h(18.0)
                            .center()
                            .radius(9.0)
                            .fill(Color::srgb(self.teal))
                            .child(self.small_meta_text(t.unread.to_string(), self.paper)),
                    );
                }
                topics_col = topics_col.child(
                    col()
                        .key(demo_topic_key(tid))
                        .role("button")
                        .label(format!("Open topic {}", t.name))
                        .w_full()
                        .min_h(56.0)
                        .px(12.0)
                        .py(8.0)
                        .gap(2.0)
                        .radius(8.0)
                        .fill(Color::srgb(self.side))
                        .border(1.0, Color::srgb(self.divider))
                        .focusable(true)
                        .tab_always(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .hover(Color::srgb(self.teal).alpha(0.08))
                        .on_press(move |s: &mut State, tx: &mut Tx| s.open_demo_topic(tid, tx))
                        .child(line1)
                        .child(line2),
                );
            }
            return pane
                .child(header)
                .child(
                    self.meta_text("Community · 3 topics", self.muted)
                        .key("topics-status")
                        .px(16.0)
                        .pb(6.0),
                )
                .child(self.h_divider())
                .child(topics_col);
        }
        let pane = if demo_is_community(chat) {
            let topic_title = s
                .active_demo_topic
                .and_then(|tid| DEMO_TOPICS.iter().find(|t| t.id == tid).map(|t| t.name))
                .unwrap_or("All messages");
            pane.on_escape(State::close_demo_topic).child(
                row()
                    .key("topic-header")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .child(self.button("Topics", true, false, State::close_demo_topic))
                    .child(
                        self.name_text(topic_title, self.teal)
                            .key("topic-title")
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    ),
            )
        } else {
            pane
        };
        let total = s.total(chat);
        let end = total - s.page * MAX_WINDOW;
        let start = end.saturating_sub(MAX_WINDOW);
        let can_older = start > 0;
        let can_newer = s.page > 0;
        let pinned = s.pinned.contains(&chat);
        let muted = s.muted.contains(&chat);
        let archived = s.archived.contains(&chat);
        let matches = if s.find_open {
            find_matches(s, chat, start, end)
        } else {
            Vec::new()
        };
        let active_match = if matches.is_empty() {
            None
        } else {
            Some(matches[s.find_index.min(matches.len() - 1)])
        };
        let mut top_row = row()
            .w_full()
            .px(16.0)
            .pt(8.0)
            .gap(6.0)
            .flex_wrap()
            .center_y();
        if narrow {
            top_row = top_row.child(
                row()
                    .key("Chats")
                    .role("button")
                    .label("Chats")
                    .min_h(44.0)
                    .min_w(44.0)
                    .px(8.0)
                    .gap(4.0)
                    .center()
                    .radius(8.0)
                    .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(self.ink).alpha(0.08))
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.select_chat(None, tx);
                    })
                    .child(icons::render(
                        IconKind::Back,
                        18.0 * self.scale.min(1.3),
                        Color::srgb(self.ink),
                    ))
                    .child(self.name_text("Chats", self.ink)),
            );
        }
        top_row = top_row
            .child(
                text(chat_title_for(s, chat))
                    .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                    .color(Color::srgb(self.ink))
                    .key("title")
                    .grow(1.0)
                    .shrink()
                    .wrap()
                    .max_lines(2)
                    .selectable(true)
                    .selection_color(self.selection_fill()),
            )
            .child(self.icon_button(
                "Older",
                "Older",
                IconKind::Up,
                can_older,
                false,
                false,
                |s, _| {
                    if let Some(chat) = s.selected {
                        let end = s.total(chat) - s.page * MAX_WINDOW;
                        if end > MAX_WINDOW {
                            s.page += 1;
                            s.reset_find();
                        }
                    }
                },
            ))
            .child(self.icon_button(
                "Newer",
                "Newer",
                IconKind::Down,
                can_newer,
                false,
                false,
                |s, _| {
                    s.page = s.page.saturating_sub(1);
                    s.reset_find();
                },
            ))
            .child(self.icon_button(
                "Latest",
                "Latest",
                IconKind::Latest,
                can_newer,
                false,
                false,
                |s, tx| {
                    s.page = 0;
                    s.reset_find();
                    if let Some(chat) = s.selected {
                        tx.scroll_to_bottom_instant(timeline_key(chat));
                    }
                },
            ))
            .child(self.icon_button(
                "Find",
                "Find",
                IconKind::Search,
                true,
                false,
                s.find_open,
                |s, tx| {
                    if s.find_open {
                        s.close_find(tx);
                    } else {
                        s.find_open = true;
                        tx.focus_when_shown("find-in-chat", true);
                    }
                },
            ))
            .child(self.icon_button(
                "Pin chat",
                if pinned { "Unpin" } else { "Pin" },
                if pinned {
                    IconKind::Pinned
                } else {
                    IconKind::Pin
                },
                true,
                false,
                pinned,
                move |s, _| s.toggle_pin(chat),
            ))
            .child(self.icon_button(
                "Mute chat",
                if muted { "Unmute" } else { "Mute" },
                if muted {
                    IconKind::Unmute
                } else {
                    IconKind::Mute
                },
                true,
                false,
                muted,
                move |s, _| s.toggle_mute(chat),
            ))
            .child(self.icon_button(
                "Archive chat",
                if archived { "Unarchive" } else { "Archive" },
                if archived {
                    IconKind::Unarchive
                } else {
                    IconKind::Archive
                },
                true,
                false,
                archived,
                move |s, _| s.toggle_archive(chat),
            ))
            .child(self.icon_button(
                "Info",
                "Info",
                IconKind::Info,
                true,
                false,
                s.info_open,
                |s, tx| {
                    if s.info_open {
                        s.close_info(tx);
                    } else {
                        s.open_info(tx);
                    }
                },
            ));
        let range = if end == 0 {
            EMPTY_CHAT.to_owned()
        } else {
            format!("{}–{} of {total}", start + 1, end)
        };
        let mut header = col()
            .key("conversation-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(top_row)
            .child(
                row()
                    .w_full()
                    .px(16.0)
                    .pb(6.0)
                    .gap(8.0)
                    .flex_wrap()
                    .center_y()
                    .child(
                        self.tabular_meta_text(format!("{range} · {DEMO_NOTICE}"), self.muted)
                            .key("range")
                            .live_region(LiveRegion::Polite),
                    ),
            );
        if s.find_open {
            let count_text = if s.find_query.text.trim().is_empty() {
                String::new()
            } else if matches.is_empty() {
                "No matches".to_owned()
            } else {
                format!(
                    "{} of {}",
                    s.find_index.min(matches.len() - 1) + 1,
                    matches.len()
                )
            };
            let has_matches = !matches.is_empty();
            let find_field = text_input(
                &s.find_query,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("find-in-chat")
            .label("Find in chat")
            .placeholder("Find in chat", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .grow(1.0)
            .shrink()
            .min_h(44.0)
            .px(10.0)
            .on_edit(|s: &mut State| &mut s.find_query)
            .on_key_preview(|s: &mut State, key, tx| {
                if matches!(key.key, Key::Escape) {
                    s.close_find(tx);
                    return true;
                }
                false
            })
            .on_submit(|s: &mut State, tx| {
                if !s.find_query.is_composing() {
                    s.step_find(true, tx);
                }
            });
            let find_box = row()
                .w_full()
                .min_h(44.0)
                .center_y()
                .grow(1.0)
                .shrink()
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider))
                .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                .child(find_field);
            header = header.child(
                row()
                    .key("find-bar")
                    .w_full()
                    .px(16.0)
                    .pb(8.0)
                    .gap(6.0)
                    .flex_wrap()
                    .center_y()
                    .child(find_box)
                    .child(
                        self.tabular_meta_text(count_text, self.muted)
                            .key("find-count")
                            .live_region(LiveRegion::Polite),
                    )
                    .child(self.icon_button(
                        "Prev",
                        "Previous match",
                        IconKind::Up,
                        has_matches,
                        false,
                        false,
                        |s, tx| s.step_find(false, tx),
                    ))
                    .child(self.icon_button(
                        "Next",
                        "Next match",
                        IconKind::Down,
                        has_matches,
                        false,
                        false,
                        |s, tx| s.step_find(true, tx),
                    ))
                    .child(self.icon_button(
                        "Close",
                        "Close find",
                        IconKind::Close,
                        true,
                        false,
                        false,
                        State::close_find,
                    )),
            );
        }
        let header = header.child(self.h_divider());
        let messages = col()
            .key("messages")
            .w_full()
            .selection_group(true)
            .virtual_rows(
                end - start,
                64.0 * self.scale,
                move |_: &State, i| format!("message-{}", start + i).into(),
                move |s, i| self.bubble(s, chat, start, end, start + i, active_match),
            );
        let timeline = col()
            .key(timeline_key(chat))
            .w_full()
            .min_h(0.0)
            .grow(1.0)
            .focusable(true)
            .tab_always(true)
            .label("Messages")
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .scroll(ScrollSpec::stick_bottom())
            .child(messages);
        let mut pane = pane
            .on_drop_files(State::on_drop_files)
            .child(header)
            .child(timeline);
        if let Some((_, ref fwd_body)) = s.forwarding {
            let body_for_send = fwd_body.clone();
            let mut picker = col()
                .key("forward-picker")
                .w_full()
                .px(16.0)
                .py(10.0)
                .gap(6.0)
                .fill(Color::srgb(self.side))
                .border(1.0, Color::srgb(self.divider))
                .on_escape(|s: &mut State, _| s.forwarding = None)
                .child(self.name_text("Forward message to…", self.ink));
            let mut row_btns = row().w_full().gap(6.0).flex_wrap();
            for target in 0..8usize {
                if demo_is_channel(target) || demo_is_community(target) {
                    continue;
                }
                let label = chat_title_for(s, target);
                let text_copy = body_for_send.clone();
                row_btns = row_btns.child(
                    row()
                        .key(format!("forward-to-{target}"))
                        .role("button")
                        .label(format!("Forward to {label}"))
                        .min_h(44.0)
                        .px(10.0)
                        .center()
                        .radius(8.0)
                        .fill(Color::srgb(self.paper))
                        .border(1.0, Color::srgb(self.divider))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .on_press(move |s: &mut State| {
                            s.sent.entry(target).or_default().push(SentMessage {
                                text: format!("Forwarded: {text_copy}"),
                                reply_to: None,
                                attachment: None,
                            });
                            s.forwarding = None;
                        })
                        .child(self.meta_text(label, self.ink)),
                );
            }
            picker = picker
                .child(row_btns)
                .child(self.button("Cancel", true, false, |s, _| s.forwarding = None));
            pane = pane.child(picker);
        }
        if let Some(url) = &s.confirm_link {
            pane = pane.child(
                row()
                    .key("confirm-link")
                    .w_full()
                    .px(16.0)
                    .py(8.0)
                    .gap(8.0)
                    .flex_wrap()
                    .center_y()
                    .fill(Color::srgb(self.side))
                    .border(1.0, Color::srgb(self.divider))
                    .on_escape(State::cancel_link_confirm)
                    .child(
                        self.meta_text(format!("Open external link? {url}"), self.ink)
                            .grow(1.0)
                            .shrink()
                            .wrap_anywhere()
                            .selectable(true)
                            .selection_color(self.selection_fill()),
                    )
                    .child(
                        self.button("Cancel", true, false, State::cancel_link_confirm)
                            .key("Cancel link"),
                    )
                    .child(
                        self.button("Open", true, true, State::confirm_open_link)
                            .key("Open link"),
                    ),
            );
        }
        pane.child(self.composer(s, chat, conv_width))
    }
}
