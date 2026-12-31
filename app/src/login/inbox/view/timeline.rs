use super::super::super::*;
use super::super::platform::{open_in_player, reveal_in_finder};
use super::super::state::{
    Inbox, attachment_summary, field_key, message_key, message_meta_text, messages_version,
    opening_status, plain_name, timeline_key, topic_key,
};
use crate::ui::format::{MIB, day_key, format_divider_date, now_unix};
use crate::ui::rich_text::{InlineSpan, RichBlock, parse_rich_blocks};
use rune::{
    Link, LinkPaint, LiveRegion, MaintainVisibleContentPosition, Pixels, ScrollSource, Span,
    SurfaceFit, rich,
};
use std::rc::Rc;
use telerush_rune::icons::IconKind;
use telerush_rune::messaging::{
    ChatKind, EntityKind, Message, ReplyInfo, Request, RichMedia, Transfer, is_safe_download_path,
};

use super::Style;

impl Style {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn message(
        self,
        chat: i64,
        can_send: bool,
        messages: &[Message],
        n: usize,
        density: Density,
        active_match: Option<i64>,
        selected_message: Option<i64>,
        highlighted_message: Option<i64>,
        copied: bool,
        thumb: Option<&(u32, u32, Pixels)>,
        topic_badge: Option<(i64, String)>,
    ) -> El {
        let m = &messages[n];
        let id = m.id;
        let is_selected = selected_message == Some(id);
        let is_highlighted = highlighted_message == Some(id);
        let same =
            n > 0 && messages[n - 1].sender == m.sender && messages[n - 1].outgoing == m.outgoing;
        let meta = message_meta_text(m);
        let bubble_label = {
            let sender_label = if m.outgoing {
                "You".to_owned()
            } else {
                plain_name(&m.sender)
            };
            if meta.is_empty() {
                format!("{sender_label}: {}", m.text)
            } else {
                format!("{sender_label}: {} ({meta})", m.text)
            }
        };
        let (bubble_px, bubble_py) = density.bubble_padding();
        let mut item = col()
            .key(format!("bubble-{chat}-{id}"))
            .max_w(560.0 * self.scale)
            .shrink()
            .px(bubble_px)
            .py(bubble_py)
            .gap(4.0)
            .radius(14.0)
            .fill(Color::srgb(if m.outgoing {
                self.selected
            } else {
                self.side
            }))
            .role("button")
            .label(bubble_label)
            .a11y_selected(is_selected)
            .focusable(true)
            .press_on_return()
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .on_press(move |s: &mut Login, _: &mut Tx| {
                if let Step::Ready(i) = &mut s.step {
                    i.highlighted_message = None;
                    i.selected_message = if i.selected_message == Some(id) {
                        None
                    } else {
                        Some(id)
                    };
                }
            })
            .on_secondary_press(move |s: &mut Login, p, tx: &mut Tx| {
                s.open_message_context_menu(chat, id, p, tx);
            });
        if is_selected {
            item = item.on_escape(|s: &mut Login, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.selected_message = None;
                }
            });
        }
        if active_match == Some(id) || is_highlighted {
            item = item.border(2.0, Color::srgb(self.teal));
        } else if is_selected {
            item = item.border(1.5, Color::srgb(self.teal));
        } else if !m.outgoing {
            item = item.border(1.0, Color::srgb(self.divider));
        }
        if !same {
            item = item.child(
                self.copy(
                    if m.outgoing {
                        "You".to_owned()
                    } else {
                        plain_name(&m.sender)
                    },
                    13.0,
                    600.0,
                    if m.outgoing { self.teal } else { self.muted },
                )
                .key("sender")
                .selectable(true)
                .selection_color(self.selection_fill())
                .wrap_anywhere()
                .shrink(),
            );
        }
        if let Some((tid, topic_name)) = topic_badge {
            item = item.child(
                row()
                    .key(format!("msg-topic-{id}-{tid}"))
                    .role("button")
                    .label(format!("Open topic {topic_name}"))
                    .focusable(true)
                    .press_on_return()
                    .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                    .on_press(move |s: &mut Login, tx: &mut Tx| s.open_topic(chat, tid, tx))
                    .child(self.copy(format!("# {topic_name}"), 12.0, 600.0, self.teal)),
            );
        }
        if let Some(reply) = &m.reply_to {
            let reply_id = reply.message_id;
            let quote_label = format!("{}: {}", reply.sender, reply.snippet);
            item = item.child(
                row()
                    .key("quoted-reply")
                    .role("button")
                    .label(format!("Jump to quoted message from {}", reply.sender))
                    .gap(8.0)
                    .center_y()
                    .focusable(true)
                    .press_on_return()
                    .on_press(move |s: &mut Login, tx: &mut Tx| {
                        s.jump_to_message(chat, reply_id, tx);
                    })
                    .child(
                        col()
                            .w(2.0)
                            .h(16.0 * self.scale)
                            .fill(Color::srgb(self.teal)),
                    )
                    .child(
                        self.copy(quote_label, 13.0, 400.0, self.muted)
                            .shrink()
                            .wrap_anywhere(),
                    ),
            );
        }
        if !m.text.is_empty() {
            let mut body_col = col().key("body").gap(4.0).shrink();
            if !m.entities.is_empty() {
                let text_str = m.text.to_string();
                let mut spans_vec = Vec::new();
                let mut links = Vec::new();
                for ent in &m.entities {
                    let start = ent.offset;
                    let end = ent.offset.saturating_add(ent.length);
                    if end > text_str.len()
                        || !text_str.is_char_boundary(start)
                        || !text_str.is_char_boundary(end)
                    {
                        continue;
                    }
                    match &ent.kind {
                        EntityKind::Bold => {
                            spans_vec.push(Span::new(start, end).bold());
                        }
                        EntityKind::Italic => {
                            spans_vec.push(Span::new(start, end).italic());
                        }
                        EntityKind::Code | EntityKind::Pre => {
                            spans_vec.push(
                                Span::new(start, end)
                                    .mono()
                                    .size(13.0 * self.scale)
                                    .bg(Color::srgb(self.paper), 3.0),
                            );
                        }
                        EntityKind::Spoiler => {
                            spans_vec.push(
                                Span::new(start, end)
                                    .color(Color::srgb(self.muted))
                                    .bg(Color::srgb(self.divider), 2.0),
                            );
                        }
                        EntityKind::Mention => {
                            spans_vec.push(Span::new(start, end).color(Color::srgb(self.teal)));
                        }
                        EntityKind::Url => {
                            let url = text_str[start..end].to_owned();
                            spans_vec.push(
                                Span::new(start, end)
                                    .color(Color::srgb(self.teal))
                                    .weight(500.0),
                            );
                            links.push((start..end, url));
                        }
                        EntityKind::TextUrl(url) => {
                            spans_vec.push(
                                Span::new(start, end)
                                    .color(Color::srgb(self.teal))
                                    .weight(500.0),
                            );
                            links.push((start..end, url.to_string()));
                        }
                    }
                }
                let mut p = rich(text_str, spans_vec)
                    .font(TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale))
                    .color(Color::srgb(self.ink))
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .shrink();
                let has_links = !links.is_empty();
                for (range, url) in links {
                    p = p.link(
                        Link::new(range, url.clone())
                            .href(url.clone())
                            .label(format!("Open link {url}"))
                            .hover(
                                LinkPaint::new()
                                    .underline(Color::srgb(self.teal))
                                    .bg(Color::srgb(self.teal).alpha(0.10)),
                            )
                            .focused(LinkPaint::new().ring(Color::srgb(self.teal), 2.0)),
                    );
                }
                if has_links {
                    p = p.on_link(|s: &mut Login, url, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.confirm_url = Some(url.to_owned());
                        }
                    });
                }
                body_col = body_col.child(p);
            } else {
                for block in parse_rich_blocks(&m.text) {
                    match block {
                        RichBlock::CodeBlock(code) => {
                            body_col = body_col.child(
                                col()
                                    .key("code-block")
                                    .shrink()
                                    .px(10.0)
                                    .py(8.0)
                                    .radius(8.0)
                                    .fill(Color::srgb(self.paper))
                                    .border(1.0, Color::srgb(self.divider))
                                    .child(
                                        text(code)
                                            .font(
                                                TextStyle::new(13.0 * self.scale, 400.0)
                                                    .family(rune::Family::Named("ui-monospace"))
                                                    .lh(18.0 * self.scale),
                                            )
                                            .color(Color::srgb(self.ink))
                                            .selectable(true)
                                            .selection_color(self.selection_fill())
                                            .wrap_anywhere()
                                            .shrink(),
                                    ),
                            );
                        }
                        RichBlock::Paragraph(spans) => {
                            let mut content = String::new();
                            let mut spans_vec = Vec::new();
                            let mut links = Vec::new();
                            for span in spans {
                                match span {
                                    InlineSpan::Plain(t) => content.push_str(&t),
                                    InlineSpan::Code(code) => {
                                        let start = content.len();
                                        content.push_str(&code);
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
                                        spans_vec.push(
                                            Span::new(start, end)
                                                .color(Color::srgb(self.teal))
                                                .weight(500.0),
                                        );
                                        links.push((start..end, url));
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
                            .selection_color(self.selection_fill())
                            .wrap_anywhere()
                            .shrink();
                            let has_links = !links.is_empty();
                            for (range, url) in links {
                                p = p.link(
                                    Link::new(range, url.clone())
                                        .href(url.clone())
                                        .label(format!("Open link {url}"))
                                        .hover(
                                            LinkPaint::new()
                                                .underline(Color::srgb(self.teal))
                                                .bg(Color::srgb(self.teal).alpha(0.10)),
                                        )
                                        .focused(
                                            LinkPaint::new().ring(Color::srgb(self.teal), 2.0),
                                        ),
                                );
                            }
                            if has_links {
                                p = p.on_link(|s: &mut Login, url, _| {
                                    if let Step::Ready(i) = &mut s.step {
                                        i.confirm_url = Some(url.to_owned());
                                    }
                                });
                            }
                            body_col = body_col.child(p);
                        }
                    }
                }
            }
            item = item.child(body_col);
        }
        if let Some(rm) = &m.rich_media {
            let mut card = col()
                .key("rich-media")
                .shrink()
                .px(10.0)
                .py(8.0)
                .gap(4.0)
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider));
            match rm {
                RichMedia::Poll {
                    question,
                    options,
                    chosen_options,
                    allows_multiple,
                    total_voters,
                    is_closed,
                } => {
                    card = card.child(
                        self.copy(plain_name(question), 14.0, 600.0, self.ink)
                            .wrap_anywhere()
                            .shrink(),
                    );
                    for (opt_idx, (opt, count, pct)) in options.iter().enumerate() {
                        let chosen = chosen_options.contains(&opt_idx);
                        let label = format!(
                            "{} {} — {}% ({})",
                            if chosen { "✓" } else { "○" },
                            plain_name(opt),
                            pct,
                            count
                        );
                        let mut opt_row = row()
                            .key(format!("poll-opt-{chat}-{id}-{opt_idx}"))
                            .w_full()
                            .px(8.0)
                            .py(5.0)
                            .radius(6.0)
                            .fill(if chosen {
                                Color::srgb(self.selected)
                            } else {
                                Color::TRANSPARENT
                            })
                            .child(
                                self.copy(
                                    label.clone(),
                                    13.0,
                                    if chosen { 600.0 } else { 400.0 },
                                    if chosen { self.teal } else { self.muted },
                                )
                                .wrap_anywhere()
                                .shrink(),
                            );
                        if !*is_closed {
                            let mut next_ids: Vec<i32> = if *allows_multiple {
                                chosen_options.iter().map(|&x| x as i32).collect()
                            } else {
                                Vec::new()
                            };
                            if chosen {
                                next_ids.retain(|&x| x != opt_idx as i32);
                            } else {
                                next_ids.push(opt_idx as i32);
                            }
                            opt_row = opt_row
                                .role("button")
                                .label(label)
                                .focusable(true)
                                .press_on_return()
                                .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                                .hover(Color::srgb(self.teal).alpha(0.08))
                                .on_press(move |s: &mut Login| {
                                    s.request(Request::VotePoll {
                                        chat,
                                        message_id: id,
                                        option_ids: next_ids.clone(),
                                    });
                                });
                        }
                        card = card.child(opt_row);
                    }
                    let footer = if *is_closed {
                        format!("Poll closed · {total_voters} votes")
                    } else {
                        format!("{total_voters} votes")
                    };
                    card = card.child(self.copy(footer, 12.0, 500.0, self.teal));
                }
                RichMedia::Voice { duration_secs } => {
                    card = card.child(self.copy(
                        format!(
                            "Voice message · {}:{:02}",
                            duration_secs / 60,
                            duration_secs % 60
                        ),
                        13.0,
                        500.0,
                        self.ink,
                    ));
                }
                RichMedia::Video {
                    duration_secs,
                    is_note,
                } => {
                    let kind = if *is_note { "Video note" } else { "Video" };
                    card = card.child(self.copy(
                        format!("{kind} · {}:{:02}", duration_secs / 60, duration_secs % 60),
                        13.0,
                        500.0,
                        self.ink,
                    ));
                }
                RichMedia::Sticker { emoji } => {
                    card = card
                        .child(self.copy(emoji.to_string(), 28.0, 400.0, self.ink))
                        .child(self.copy("Sticker", 12.0, 400.0, self.muted));
                }
            }
            item = item.child(card);
        }
        if let Some(file) = &m.attachment {
            if let Some((tw, th, pixels)) = thumb {
                let max_w = 260.0 * self.scale;
                let max_h = 220.0 * self.scale;
                let ratio = (max_w / (*tw).max(1) as f32)
                    .min(max_h / (*th).max(1) as f32)
                    .min(1.0);
                let disp_w = ((*tw as f32) * ratio).max(48.0);
                let disp_h = ((*th as f32) * ratio).max(36.0);
                item = item.child(
                    row()
                        .key("photo-thumb")
                        .role("button")
                        .label("Open image preview")
                        .radius(8.0)
                        .border(1.0, Color::srgb(self.divider))
                        .fill(Color::srgb(self.paper))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .on_press(move |s: &mut Login, tx: &mut Tx| s.open_viewer(chat, id, tx))
                        .child(
                            row()
                                .size(disp_w, disp_h)
                                .pixels_fit(pixels, SurfaceFit::Fit)
                                .label("Photo thumbnail"),
                        ),
                );
            }
            item = item.child(
                self.copy(attachment_summary(file), 13.0, 400.0, self.muted)
                    .key("file")
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .shrink(),
            );
            item = item.child(match file.status {
                Transfer::Available if file.size <= 20 * MIB => row().child(self.icon_button(
                    format!("download-{chat}-{id}"),
                    "Download to Downloads",
                    IconKind::Download,
                    false,
                    false,
                    true,
                    move |s, _| {
                        if s.inbox().and_then(|i| i.active(chat)).is_some() {
                            s.request(Request::Download { chat, message: id });
                        }
                    },
                )),
                Transfer::Downloading => self
                    .copy(
                        file.progress.map_or_else(
                            || "Downloading…".to_owned(),
                            |p| format!("Downloading · {p}%"),
                        ),
                        13.0,
                        400.0,
                        self.muted,
                    )
                    .key("transfer"),
                Transfer::Failed => col()
                    .key("transfer")
                    .gap(4.0)
                    .child(
                        self.copy("Download failed. Try again.", 13.0, 400.0, self.muted)
                            .wrap_anywhere()
                            .shrink(),
                    )
                    .child(self.button_with_key(
                        "retry-download",
                        "Try again",
                        true,
                        move |s, _| s.request(Request::Download { chat, message: id }),
                    )),
                Transfer::Saved => {
                    let mut saved_actions = row()
                        .gap(6.0)
                        .flex_wrap()
                        .center_y()
                        .child(
                            self.copy("Saved to Downloads.", 13.0, 400.0, self.muted)
                                .key("transfer")
                                .wrap_anywhere()
                                .shrink(),
                        )
                        .child(self.icon_button(
                            format!("view-{chat}-{id}"),
                            "View attachment",
                            IconKind::View,
                            false,
                            false,
                            true,
                            move |s, tx| s.open_viewer(chat, id, tx),
                        ));
                    if let Some(saved_path) = file.saved_path.clone()
                        && is_safe_download_path(&saved_path)
                    {
                        if matches!(file.label.as_ref(), "Voice" | "Video" | "Video note") {
                            let player_path = saved_path.clone();
                            saved_actions = saved_actions.child(
                                self.button("Open in player", true, move |_, _| {
                                    let _ = open_in_player(&player_path);
                                })
                                .key(format!("open-player-{chat}-{id}")),
                            );
                        }
                        saved_actions = saved_actions.child(
                            self.button("Reveal in Finder", true, move |_, _| {
                                let _ = reveal_in_finder(&saved_path);
                            })
                            .key(format!("reveal-{chat}-{id}")),
                        );
                    }
                    saved_actions
                }
                _ => self
                    .copy(
                        "Download unavailable. Limit: 20 MiB.",
                        13.0,
                        400.0,
                        self.muted,
                    )
                    .key("transfer")
                    .wrap_anywhere()
                    .shrink(),
            });
        }
        if m.failed {
            item = item.child(
                self.copy(
                    "Not sent. Check your connection and try again.",
                    13.0,
                    400.0,
                    self.muted,
                )
                .key("delivery")
                .wrap_anywhere()
                .shrink(),
            );
        }
        if !meta.is_empty() {
            item = item.child(
                row()
                    .key("meta-row")
                    .justify_end()
                    .child(self.copy(meta, 12.0, 400.0, self.muted).key("meta")),
            );
        }
        if !m.reactions.is_empty() {
            let mut r_row = row().key("reactions-row").gap(4.0).flex_wrap();
            for r in &m.reactions {
                let emoji = r.emoji.to_string();
                let next_add = !r.chosen;
                r_row = r_row.child(
                    row()
                        .key(format!("react-{chat}-{id}-{}", r.emoji))
                        .role("button")
                        .label(format!("Reaction {} {}", r.emoji, r.count))
                        .px(6.0)
                        .min_h(24.0)
                        .center()
                        .radius(12.0)
                        .fill(Color::srgb(if r.chosen {
                            self.selected
                        } else {
                            self.paper
                        }))
                        .border(
                            1.0,
                            Color::srgb(if r.chosen { self.teal } else { self.divider }),
                        )
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut Login| {
                            s.request(Request::ToggleReaction {
                                chat,
                                message_id: id,
                                emoji: emoji.clone(),
                                add: next_add,
                            });
                        })
                        .child(self.copy(
                            format!("{} {}", r.emoji, r.count),
                            12.0,
                            500.0,
                            if r.chosen { self.teal } else { self.ink },
                        )),
                );
            }
            item = item.child(r_row);
        }
        if m.failed && !m.retry_allowed {
            item = item.child(
                self.copy("This message can’t be retried.", 13.0, 400.0, self.muted)
                    .key("retry-unavailable")
                    .wrap_anywhere()
                    .shrink(),
            );
        }
        if m.failed && m.retry_allowed && can_send {
            item = item.child(row().key("retry-row").child(self.icon_button(
                format!("retry-{chat}-{id}"),
                "Retry sending message",
                IconKind::Retry,
                false,
                false,
                true,
                move |s, _| {
                    s.request(Request::Resend { chat, message: id });
                },
            )));
        }
        let mut group = col()
            .gap(2.0)
            .max_w(560.0 * self.scale)
            .shrink()
            .child(item);
        if is_selected {
            let mut ctx_actions = row().key("message-actions").gap(6.0).flex_wrap().center_y();
            if can_send {
                let snippet: String = m.text.replace('\n', " ").chars().take(80).collect();
                let reply_info = ReplyInfo {
                    message_id: id,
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
                ctx_actions = ctx_actions.child(self.icon_button(
                    format!("reply-{chat}-{id}"),
                    "Reply to message",
                    IconKind::Reply,
                    false,
                    false,
                    true,
                    move |s, tx| {
                        if let Step::Ready(i) = &mut s.step {
                            i.replying_to = Some((chat, reply_info.clone()));
                            Login::restore_edit_draft(i);
                            i.selected_message = None;
                            tx.focus(field_key(chat), true);
                        }
                    },
                ));
            }
            if !m.text.is_empty() {
                let copy_text = m.text.to_string();
                ctx_actions = ctx_actions.child(self.icon_button(
                    format!("copy-{chat}-{id}"),
                    "Copy message",
                    IconKind::Copy,
                    false,
                    false,
                    true,
                    move |s, tx| {
                        tx.copy(copy_text.clone());
                        if let Step::Ready(i) = &mut s.step {
                            i.copied_msg = Some((chat, id));
                        }
                    },
                ));
                if copied {
                    ctx_actions = ctx_actions.child(
                        self.copy("Copied", 13.0, 400.0, self.muted)
                            .key("copied")
                            .live_region(LiveRegion::Polite),
                    );
                }
            }
            if m.outgoing && !m.pending && !m.failed && !m.text.is_empty() && can_send {
                let edit_text = m.text.to_string();
                ctx_actions = ctx_actions
                    .child(self.icon_button(
                        format!("edit-{chat}-{id}"),
                        "Edit message",
                        IconKind::Edit,
                        false,
                        false,
                        true,
                        move |s, tx| {
                            if let Step::Ready(i) = &mut s.step {
                                if i.editing_message != Some((chat, id)) {
                                    Login::restore_edit_draft(i);
                                    i.edit_draft = Some(std::mem::take(&mut i.draft));
                                }
                                i.editing_message = Some((chat, id));
                                i.deleting_message = None;
                                i.draft.text = edit_text.clone();
                                tx.focus(field_key(chat), true);
                            }
                        },
                    ))
                    .child(self.icon_button(
                        format!("delete-{chat}-{id}"),
                        "Delete message",
                        IconKind::Delete,
                        false,
                        false,
                        true,
                        move |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.deleting_message = Some((chat, id));
                            }
                        },
                    ));
            }
            group = group.child(ctx_actions);
        }
        let bubble_row = if m.outgoing {
            row().w_full().justify_end().child(group)
        } else {
            row().w_full().child(group)
        };
        let mut wrapper = col()
            .w_full()
            .px(16.0)
            .pt(if n == 0 {
                12.0
            } else if same {
                4.0
            } else {
                density.speaker_gap()
            })
            .pb(if n + 1 == messages.len() { 12.0 } else { 0.0 });
        if m.date > 0 && (n == 0 || day_key(messages[n - 1].date) != day_key(m.date)) {
            wrapper = wrapper.child(
                row().w_full().center().py(6.0).child(
                    self.copy(
                        format_divider_date(m.date, now_unix()),
                        12.0,
                        600.0,
                        self.muted,
                    )
                    .key("date-divider"),
                ),
            );
        }
        wrapper.child(bubble_row)
    }

    pub(super) fn conversation(
        self,
        i: &Inbox,
        narrow: bool,
        width: f32,
        settings: AppConfig,
    ) -> El {
        let mut pane = col().key("conversation").grow(1.0).shrink().h_full();
        let Some(id) = i.selected else {
            return pane.center().child(
                self.hint("Choose a chat to read its messages.")
                    .key("choose")
                    .padding(16.0),
            );
        };
        pane = pane.on_drop_files(move |s: &mut Login, paths, tx| s.drop_files(id, paths, tx));
        let c = i.active(id);
        let mut controls = row()
            .key("history-controls")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(6.0)
            .flex_wrap()
            .center_y();
        if narrow || c.is_none() {
            controls = controls.child(self.icon_text_button(
                "Chats",
                "Chats",
                "Chats",
                IconKind::Back,
                false,
                |s, tx| s.select(None, tx),
            ));
        }
        let title = i
            .snapshot
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map(|chat| plain_name(&chat.title));
        if let Some(title) = title {
            controls = controls.child(
                self.copy(title, 16.0, 650.0, self.ink)
                    .key("title")
                    .grow(1.0)
                    .shrink()
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .max_lines(2),
            );
        }
        let Some(c) = c else {
            let status = opening_status(i.snapshot.notice.is_some());
            let opening = col().key("opening").w_full().padding(16.0).gap(4.0);
            return pane
                .child(controls)
                .child(self.hline())
                .child(opening.child(self.hint(status).live_region(LiveRegion::Polite)));
        };
        let snap = &i.snapshot;
        let is_pinned = i.pinned.contains(&id);
        if c.is_forum && snap.active_topic.is_none() && !snap.viewing_all_messages {
            let mut subtitle_parts = vec!["Community".to_owned()];
            if c.member_count > 0 {
                subtitle_parts.push(format!("{} members", c.member_count));
            }
            if !snap.topics.is_empty() {
                subtitle_parts.push(format!("{} topics", snap.topics.len()));
            }
            if c.can_create_topics {
                controls = controls.child(self.button_with_key(
                    "new-topic-btn",
                    "New topic",
                    true,
                    |s, tx| {
                        if let Step::Ready(i) = &mut s.step {
                            i.new_topic_open = !i.new_topic_open;
                            if i.new_topic_open {
                                tx.focus_when_shown("new-topic-input", true);
                            } else {
                                i.new_topic_name.text.clear();
                            }
                        }
                    },
                ));
            }
            controls = controls
                .child(
                    self.button_with_key("all-messages", "All messages", true, move |s, tx| {
                        s.open_all_messages(id, tx)
                    }),
                )
                .child(self.button_with_key(
                    "refresh-topics",
                    "Refresh",
                    !snap.loading_topics,
                    move |s, _| s.request(Request::RefreshTopics(id)),
                ))
                .child(self.icon_button(
                    "Info",
                    "Info",
                    IconKind::Info,
                    false,
                    i.info_open,
                    true,
                    Login::toggle_info,
                ));
            let filtered_topics = i.filtered_topics();
            let topic_ids = Rc::new(
                filtered_topics
                    .iter()
                    .map(|t| t.thread_id)
                    .collect::<Vec<_>>(),
            );
            let topic_ids_for_search = Rc::clone(&topic_ids);
            let search_field = text_input(
                &i.topic_search,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("topic-search")
            .label("Search topics")
            .placeholder("Search topics", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .w_full()
            .on_edit_opt(|s: &mut Login| match &mut s.step {
                Step::Ready(i) => Some(&mut i.topic_search),
                _ => None,
            })
            .on_escape(move |s: &mut Login, tx| {
                let had_text = if let Step::Ready(i) = &mut s.step {
                    let had = !i.topic_search.text.is_empty();
                    i.topic_search.text.clear();
                    had
                } else {
                    false
                };
                if had_text {
                    s.request(Request::SearchTopics {
                        chat: id,
                        query: String::new(),
                    });
                    tx.focus("topic-search", true);
                }
            })
            .on_key_preview(move |_: &mut Login, key, tx| {
                if matches!(key.key, Key::Down)
                    && let Some(&first_tid) = topic_ids_for_search.first()
                {
                    tx.scroll_into_view(topic_key(id, first_tid));
                    tx.focus_when_shown(topic_key(id, first_tid), true);
                    return true;
                }
                false
            })
            .on_submit(move |s: &mut Login, _| {
                if let Some(q) = s
                    .inbox()
                    .filter(|i| !i.topic_search.is_composing())
                    .map(|i| i.topic_search.text.trim().to_owned())
                {
                    s.request(Request::SearchTopics { chat: id, query: q });
                }
            });
            let mut search_box = row()
                .key("topic-search-bar")
                .w_full()
                .min_h(44.0)
                .pl(10.0)
                .pr(if i.topic_search.text.is_empty() {
                    10.0
                } else {
                    2.0
                })
                .gap(6.0)
                .center_y()
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider))
                .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                .child(icons::render(
                    IconKind::Search,
                    15.0,
                    Color::srgb(self.muted),
                ))
                .child(row().grow(1.0).shrink().center_y().child(search_field));
            if !i.topic_search.text.is_empty() {
                search_box = search_box.child(self.icon_button(
                    "Clear topic search",
                    "Clear topic search",
                    IconKind::Close,
                    false,
                    false,
                    true,
                    move |s, tx| {
                        if let Step::Ready(i) = &mut s.step {
                            i.topic_search.text.clear();
                        }
                        s.request(Request::SearchTopics {
                            chat: id,
                            query: String::new(),
                        });
                        tx.focus("topic-search", true);
                    },
                ));
            }
            let mut list_body = col()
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
            if snap.loading_topics {
                list_body = list_body.child(
                    self.hint("Loading topics…")
                        .key("topics-loading")
                        .px(8.0)
                        .py(6.0),
                );
            } else if filtered_topics.is_empty() {
                let empty_msg = if !i.topic_search.text.trim().is_empty() {
                    "No matching topics."
                } else {
                    "No topics yet."
                };
                list_body = list_body.child(
                    row()
                        .w_full()
                        .px(8.0)
                        .py(6.0)
                        .gap(8.0)
                        .center_y()
                        .child(self.hint(empty_msg).key("topics-empty"))
                        .child(
                            self.button_with_key("retry-topics", "Retry", true, move |s, _| {
                                s.request(Request::RefreshTopics(id))
                            }),
                        ),
                );
            }
            for (pos, topic) in filtered_topics.iter().enumerate() {
                let draft = i
                    .topic_drafts
                    .get(&(id, topic.thread_id))
                    .map(|d| d.text.trim())
                    .filter(|s| !s.is_empty());
                list_body =
                    list_body.child(self.topic_row(id, topic, pos, Rc::clone(&topic_ids), draft));
            }
            if snap.more_topics && !snap.loading_topics {
                list_body = list_body.child(row().px(4.0).py(6.0).child(self.button_with_key(
                    "Load more topics",
                    "Load more topics",
                    true,
                    move |s, _| s.request(Request::MoreTopics(id)),
                )));
            }
            let mut out = pane
                .child(controls)
                .child(
                    self.hint(subtitle_parts.join(" · "))
                        .key("topics-status")
                        .px(16.0)
                        .pb(6.0)
                        .live_region(LiveRegion::Polite),
                )
                .child(row().w_full().px(12.0).pb(8.0).child(search_box));
            if i.new_topic_open {
                let name_input = text_input(
                    &i.new_topic_name,
                    TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
                )
                .key("new-topic-input")
                .label("New topic name")
                .placeholder("Topic name", Color::srgb(self.muted))
                .single_line()
                .color(Color::srgb(self.ink))
                .w_full()
                .on_edit_opt(|s: &mut Login| match &mut s.step {
                    Step::Ready(i) => Some(&mut i.new_topic_name),
                    _ => None,
                })
                .on_escape(|s: &mut Login, tx| {
                    if let Step::Ready(i) = &mut s.step {
                        i.new_topic_open = false;
                        i.new_topic_name.text.clear();
                    }
                    tx.focus("new-topic-btn", true);
                })
                .on_submit(move |s: &mut Login, tx| s.submit_new_topic(id, tx));
                out = out.child(
                    row()
                        .key("new-topic-bar")
                        .w_full()
                        .px(12.0)
                        .pb(8.0)
                        .gap(6.0)
                        .center_y()
                        .child(
                            row()
                                .grow(1.0)
                                .shrink()
                                .min_h(44.0)
                                .px(10.0)
                                .center_y()
                                .radius(8.0)
                                .fill(Color::srgb(self.paper))
                                .border(1.0, Color::srgb(self.divider))
                                .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                                .child(name_input),
                        )
                        .child(self.button_with_key(
                            "create-topic-submit",
                            "Create",
                            !i.new_topic_name.text.trim().is_empty(),
                            move |s, tx| s.submit_new_topic(id, tx),
                        ))
                        .child(self.button_with_key(
                            "create-topic-cancel",
                            "Cancel",
                            true,
                            |s, tx| {
                                if let Step::Ready(i) = &mut s.step {
                                    i.new_topic_open = false;
                                    i.new_topic_name.text.clear();
                                }
                                tx.focus("new-topic-btn", true);
                            },
                        )),
                );
            }
            return out.child(self.hline()).child(list_body);
        }
        if let Some(tid) = snap.active_topic {
            let topic_name = snap
                .topics
                .iter()
                .find(|t| t.thread_id == tid)
                .map(|t| plain_name(&t.name))
                .unwrap_or_else(|| "Topic".to_owned());
            let mut topic_bar = row()
                .key("topic-header")
                .w_full()
                .px(16.0)
                .py(4.0)
                .gap(8.0)
                .center_y()
                .child(self.icon_text_button(
                    "back-to-topics",
                    "Back to topics",
                    "Topics",
                    IconKind::Back,
                    false,
                    move |s, tx| s.close_topic(id, tx),
                ))
                .child(
                    self.copy(topic_name, 14.0, 600.0, self.teal)
                        .key("topic-title")
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                );
            if snap.topics.iter().any(|t| t.thread_id == tid && t.closed) {
                topic_bar = topic_bar.child(self.copy("Closed", 12.0, 500.0, self.muted));
            }
            pane = pane
                .on_escape(move |s: &mut Login, tx| s.close_topic(id, tx))
                .child(topic_bar);
        } else if snap.viewing_all_messages && c.is_forum {
            pane = pane
                .on_escape(move |s: &mut Login, tx| s.close_topic(id, tx))
                .child(
                    row()
                        .key("topic-header")
                        .w_full()
                        .px(16.0)
                        .py(4.0)
                        .gap(8.0)
                        .center_y()
                        .child(self.icon_text_button(
                            "back-to-topics",
                            "Back to topics",
                            "Topics",
                            IconKind::Back,
                            false,
                            move |s, tx| s.close_topic(id, tx),
                        ))
                        .child(
                            self.copy("All messages", 14.0, 600.0, self.teal)
                                .key("topic-title")
                                .grow(1.0)
                                .shrink()
                                .truncate(),
                        ),
                );
        }
        let busy = snap.loading_history;
        controls = controls
            .child(self.icon_button(
                "Older",
                "Older",
                IconKind::Up,
                false,
                false,
                !busy && snap.more_history,
                move |s, _| s.request(Request::Older(id)),
            ))
            .child(self.icon_button(
                "Latest",
                "Latest",
                IconKind::Latest,
                false,
                false,
                true,
                move |s, tx| {
                    s.request(Request::Latest(id));
                    tx.scroll_to_bottom_instant(timeline_key(id));
                },
            ))
            .child(self.icon_button(
                "Pin chat",
                if is_pinned { "Unpin" } else { "Pin" },
                if is_pinned {
                    IconKind::Pinned
                } else {
                    IconKind::Pin
                },
                false,
                is_pinned,
                true,
                move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && !i.pinned.remove(&id)
                    {
                        i.pinned.insert(id);
                    }
                },
            ))
            .child(self.icon_button(
                "Find",
                "Find",
                IconKind::Search,
                false,
                i.find_open,
                true,
                Login::toggle_find,
            ))
            .child(self.icon_button(
                "Info",
                "Info",
                IconKind::Info,
                false,
                i.info_open,
                true,
                Login::toggle_info,
            ));
        let (status, status_color) = if busy {
            ("Loading earlier messages…".into(), self.muted)
        } else if c.typing {
            ("Typing…".into(), self.teal)
        } else if c.kind == ChatKind::Private && !c.status.is_empty() {
            (
                plain_name(&c.status),
                if c.online { self.teal } else { self.muted },
            )
        } else if snap.messages.is_empty() && snap.notice.is_none() && c.can_send {
            (
                "No messages yet. Write the first message below.".into(),
                self.muted,
            )
        } else {
            (
                format!("{} messages loaded", snap.messages.len()),
                self.muted,
            )
        };
        pane = pane
            .child(controls)
            .child(
                self.copy(status, 13.0, 400.0, status_color)
                    .key("history-status")
                    .px(16.0)
                    .pb(6.0)
                    .w_full()
                    .wrap()
                    .live_region(LiveRegion::Polite),
            )
            .child(self.hline());
        if let Some((from_chat, msg_id, ref snippet)) = i.forwarding {
            let targets: Vec<(i64, String)> = i
                .snapshot
                .chats
                .iter()
                .filter(|c| c.can_send)
                .take(8)
                .map(|c| (c.id, plain_name(&c.title)))
                .collect();
            let mut picker = col()
                .key("forward-picker")
                .w_full()
                .padding(16.0)
                .gap(8.0)
                .on_escape(|s: &mut Login, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.forwarding = None;
                    }
                })
                .child(self.copy("Forward message to…", 16.0, 650.0, self.ink))
                .child(
                    self.hint(plain_name(snippet))
                        .key("forward-snippet")
                        .shrink(),
                );
            for (to_id, to_title) in targets {
                picker = picker.child(
                    row()
                        .key(format!("forward-to-{to_id}"))
                        .role("button")
                        .label(format!("Forward to {to_title}"))
                        .w_full()
                        .min_h(44.0)
                        .px(12.0)
                        .center_y()
                        .radius(8.0)
                        .fill(Color::srgb(self.side))
                        .border(1.0, Color::srgb(self.divider))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                        .hover(Color::srgb(self.teal).alpha(0.08))
                        .on_press(move |s: &mut Login| {
                            if let Step::Ready(i) = &mut s.step {
                                i.forwarding = None;
                            }
                            s.request(Request::Forward {
                                from_chat,
                                message_id: msg_id,
                                to_chat: to_id,
                            });
                        })
                        .child(self.copy(to_title, 14.0, 500.0, self.ink)),
                );
            }
            picker = picker.child(row().child(self.button("Cancel", true, |s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.forwarding = None;
                }
            })));
            return pane.child(picker);
        }
        if let Some(url) = &i.confirm_url {
            return pane.child(self.url_confirm_view(url));
        }
        if let Some(f) = &i.file {
            return pane.child(self.confirm(c, f));
        }
        if let Some(v) = &i.viewing_attachment {
            return pane.child(self.attachment_viewer(v, i.viewer_copied));
        }
        if let Some(pinned) = &snap.pinned_message {
            let pinned_id = pinned.message_id;
            let snippet = format!("Pinned · {}", plain_name(&pinned.snippet));
            pane = pane
                .child(
                    row()
                        .key("pinned-banner")
                        .role("button")
                        .label(format!(
                            "Jump to pinned message: {}",
                            plain_name(&pinned.snippet)
                        ))
                        .w_full()
                        .min_h(40.0)
                        .px(16.0)
                        .py(6.0)
                        .gap(8.0)
                        .center_y()
                        .fill(Color::srgb(self.side))
                        .focusable(true)
                        .press_on_return()
                        .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                        .hover(Color::srgb(self.teal).alpha(0.08))
                        .on_press(move |s: &mut Login, tx: &mut Tx| {
                            s.jump_to_message(id, pinned_id, tx);
                        })
                        .child(
                            col()
                                .w(2.0)
                                .h(18.0 * self.scale)
                                .fill(Color::srgb(self.teal)),
                        )
                        .child(
                            self.copy(snippet, 13.0, 500.0, self.ink)
                                .grow(1.0)
                                .shrink()
                                .truncate(),
                        ),
                )
                .child(self.hline());
        }
        let find_matches = if i.find_open {
            i.find_matches(id)
        } else {
            Vec::new()
        };
        let active_match = if i.find_open && !find_matches.is_empty() {
            Some(find_matches[i.find_active % find_matches.len()])
        } else {
            None
        };
        if i.find_open {
            let find_query_empty = i.find.text.trim().is_empty();
            let count_text = if find_query_empty {
                String::new()
            } else if find_matches.is_empty() {
                "No matches".to_owned()
            } else {
                format!(
                    "{} of {}",
                    (i.find_active % find_matches.len()) + 1,
                    find_matches.len()
                )
            };
            let find_field = text_input(
                &i.find,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("find-in-chat")
            .label("Find in chat")
            .placeholder("Find in chat", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .w_full()
            .on_edit_opt(|s: &mut Login| match &mut s.step {
                Step::Ready(i) => {
                    i.find_active = 0;
                    Some(&mut i.find)
                }
                _ => None,
            })
            .on_escape(Login::close_find)
            .on_submit(move |s: &mut Login, tx| {
                if s.inbox().is_some_and(|i| !i.find.is_composing()) {
                    s.step_find(id, true, tx);
                }
            });
            let find_box = row()
                .key("find-box")
                .grow(1.0)
                .shrink()
                .min_h(44.0)
                .px(10.0)
                .center_y()
                .radius(8.0)
                .fill(Color::srgb(self.paper))
                .border(1.0, Color::srgb(self.divider))
                .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                .child(find_field);
            let mut find_bar = row()
                .key("find-bar")
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(6.0)
                .center_y()
                .flex_wrap()
                .on_escape(Login::close_find)
                .child(find_box);
            if !count_text.is_empty() {
                find_bar = find_bar.child(
                    self.copy(count_text, 13.0, 400.0, self.muted)
                        .key("find-count")
                        .live_region(LiveRegion::Polite),
                );
            }
            let has_matches = !find_matches.is_empty();
            find_bar = find_bar
                .child(self.icon_button(
                    "Find prev",
                    "Prev",
                    IconKind::Up,
                    false,
                    false,
                    has_matches,
                    move |s, tx| s.step_find(id, false, tx),
                ))
                .child(self.icon_button(
                    "Find next",
                    "Next",
                    IconKind::Down,
                    false,
                    false,
                    has_matches,
                    move |s, tx| s.step_find(id, true, tx),
                ))
                .child(self.icon_button(
                    "Close find",
                    "Close",
                    IconKind::Close,
                    false,
                    false,
                    true,
                    Login::close_find,
                ));
            pane = pane.child(find_bar).child(self.hline());
        }
        let can_send = c.can_send;
        let density = settings.density;
        let selected_message = i.selected_message;
        let highlighted_message = i.highlighted_message;
        pane.child(
            col()
                .key(timeline_key(id))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .focusable(true)
                .tab_always(true)
                .label("Messages")
                .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                .scroll(ScrollSpec::stick_bottom())
                .on_scroll_offset_state(|s: &mut Login, pos, tx| {
                    if pos.source == ScrollSource::Direct
                        && let Some(chat) = s.inbox().and_then(|i| i.selected)
                    {
                        s.read_visible(chat, tx);
                    }
                })
                .maintain_visible_content_position(MaintainVisibleContentPosition::follow_bottom(
                    4.0,
                ))
                .child(
                    col()
                        .key("message-rows")
                        .w_full()
                        .selection_group(true)
                        .virtual_rows(
                            snap.messages.len(),
                            52.0 * self.scale,
                            move |s: &Login, n| {
                                message_key(id, s.inbox().unwrap().snapshot.messages[n].id).into()
                            },
                            move |s, n| {
                                let inbox = s.inbox().unwrap();
                                let msg_id = inbox.snapshot.messages[n].id;
                                let thumb = inbox.snapshot.messages[n]
                                    .attachment
                                    .as_ref()
                                    .and_then(|a| {
                                        let is_img = a.label.as_ref() == "Photo"
                                            || a.mime_type
                                                .as_deref()
                                                .is_some_and(|mt| mt.starts_with("image/"));
                                        if !is_img {
                                            return None;
                                        }
                                        let p = a.saved_path.as_ref().or(a.local_path.as_ref())?;
                                        inbox.thumbnails.get(p)
                                    });
                                let topic_badge = if inbox.snapshot.viewing_all_messages {
                                    inbox.snapshot.messages[n].topic_id.and_then(|tid| {
                                        inbox
                                            .snapshot
                                            .topics
                                            .iter()
                                            .find(|t| t.thread_id == tid)
                                            .map(|t| (tid, plain_name(&t.name)))
                                    })
                                } else {
                                    None
                                };
                                self.message(
                                    id,
                                    can_send,
                                    &inbox.snapshot.messages,
                                    n,
                                    density,
                                    active_match,
                                    selected_message,
                                    highlighted_message,
                                    inbox.copied_msg == Some((id, msg_id)),
                                    thumb,
                                    topic_badge,
                                )
                            },
                        )
                        .virtual_rows_version((
                            self.paper,
                            self.scale.to_bits(),
                            density as u8,
                            active_match,
                            selected_message,
                            highlighted_message,
                            i.copied_msg,
                            i.thumbnails.len(),
                            messages_version(&snap.messages),
                        )),
                ),
        )
        .child(self.composer(i, c, width, settings.send_shortcut))
    }
}
