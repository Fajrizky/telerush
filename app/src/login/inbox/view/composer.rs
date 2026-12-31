use super::super::super::*;
use super::super::state::{Inbox, field_key, timeline_key};
use rune::{LiveRegion, auto_grow};
use telerush_rune::icons::IconKind;
use telerush_rune::messaging::{Chat, ChatKind, Request};

use super::Style;

impl Style {
    pub(super) fn composer(
        self,
        i: &Inbox,
        c: &Chat,
        width: f32,
        send_shortcut: SendShortcut,
    ) -> El {
        let id = c.id;
        let mut composer = col().key("reply").w_full().child(self.hline());
        if i.snapshot.detached {
            composer = composer.child(
                row()
                    .key("jump-latest")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .child(
                        self.copy("Viewing older messages", 13.0, 400.0, self.muted)
                            .grow(1.0),
                    )
                    .child(self.icon_text_button(
                        "Jump to latest",
                        "Jump to latest",
                        "Latest",
                        IconKind::Latest,
                        false,
                        move |s, tx| {
                            s.request(Request::Latest(id));
                            tx.scroll_to_bottom_instant(timeline_key(id));
                        },
                    )),
            );
        }
        if let Some((del_chat, del_id)) = i.deleting_message
            && del_chat == id
        {
            composer = composer.child(
                row()
                    .key("delete-confirm")
                    .w_full()
                    .px(16.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .flex_wrap()
                    .on_escape(|s: &mut Login, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.deleting_message = None;
                        }
                    })
                    .child(
                        self.copy("Delete this message for everyone?", 13.0, 600.0, self.ink)
                            .grow(1.0),
                    )
                    .child(self.button_with_key(
                        "Delete message",
                        "Delete message",
                        true,
                        move |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.deleting_message = None;
                                i.selected_message = None;
                            }
                            s.request(Request::Delete {
                                chat: del_chat,
                                message: del_id,
                            });
                        },
                    ))
                    .child(
                        self.button_with_key("Cancel delete", "Cancel", true, |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.deleting_message = None;
                            }
                        }),
                    ),
            );
        }
        if i.editing_message.is_some_and(|(c_id, _)| c_id == id) {
            composer = composer.child(
                row()
                    .key("editing-banner")
                    .w_full()
                    .px(16.0)
                    .py(4.0)
                    .gap(8.0)
                    .center_y()
                    .on_escape(Login::cancel_edit)
                    .child(
                        self.copy("Editing message", 13.0, 600.0, self.teal)
                            .grow(1.0),
                    )
                    .child(self.icon_button(
                        "Cancel edit",
                        "Cancel edit",
                        IconKind::Close,
                        false,
                        false,
                        true,
                        Login::cancel_edit,
                    )),
            );
        }
        if let Some((reply_chat, ref info)) = i.replying_to
            && reply_chat == id
        {
            composer = composer.child(
                row()
                    .key("replying-banner")
                    .w_full()
                    .px(16.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .child(
                        col()
                            .w(2.0)
                            .h(18.0 * self.scale)
                            .fill(Color::srgb(self.teal)),
                    )
                    .child(
                        self.copy(
                            format!("Replying to {}: {}", info.sender, info.snippet),
                            13.0,
                            500.0,
                            self.teal,
                        )
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                    )
                    .child(self.icon_button(
                        "cancel-reply",
                        "Cancel reply",
                        IconKind::Close,
                        false,
                        false,
                        true,
                        |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.replying_to = None;
                            }
                        },
                    )),
            );
        }
        if let Some(error) = i.error {
            composer = composer.child(
                self.hint(error)
                    .key("composer-error")
                    .px(16.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let char_count = i.draft.text.chars().count();
        if c.can_send && char_count >= 3500 {
            composer = composer.child(
                self.hint(format!("{char_count} / 4,096"))
                    .key("char-count")
                    .px(16.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let stacked = width < 520.0 * self.scale;
        let mut bar = if stacked { col() } else { row().center_y() }
            .key("composer")
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(8.0);
        let mut actions = row().key("composer-actions").gap(8.0).center_y();
        if c.can_document || c.can_photo {
            actions = actions.child(self.icon_button(
                "Attach",
                "Attach",
                IconKind::Attach,
                false,
                false,
                i.choosing.is_none(),
                move |s, _| s.pick(id),
            ));
        }
        if c.can_photo {
            actions = actions.child(self.button_with_key(
                "paste-image-btn",
                "Paste image",
                true,
                move |s, tx| s.paste_image_from_clipboard(id, tx),
            ));
        }
        if c.not_joined {
            return composer.child(
                row()
                    .key("join-chat-bar")
                    .w_full()
                    .px(16.0)
                    .py(10.0)
                    .gap(8.0)
                    .center_y()
                    .child(self.hint("Join this chat to participate.").grow(1.0))
                    .child(
                        self.button_with_key("join-chat-btn", "Join", true, move |s, _| {
                            s.request(Request::JoinChat(id));
                        }),
                    ),
            );
        }
        let closed_topic = i.snapshot.active_topic.is_some_and(|tid| {
            i.snapshot
                .topics
                .iter()
                .any(|t| t.thread_id == tid && t.closed)
        });
        if !c.can_send || closed_topic {
            let notice = if closed_topic {
                "This topic is closed."
            } else if c.kind == ChatKind::Channel {
                "Broadcast channel — read only."
            } else {
                "You can’t send text in this chat."
            };
            let mut ro_bar = bar.child(self.hint(notice).key("read-only").shrink());
            if c.can_send || closed_topic {
                // Keep actions empty when closed topic blocks sends.
            } else {
                ro_bar = ro_bar.child(actions);
            }
            return composer.child(ro_bar);
        }
        let mut field = text_input(
            &i.draft,
            TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale),
        )
        .key(field_key(id))
        .label("Message")
        .placeholder(
            if send_shortcut == SendShortcut::CmdReturnSends {
                "Message (Cmd+Return to send)"
            } else {
                "Message"
            },
            Color::srgb(self.muted),
        )
        .color(Color::srgb(self.ink))
        .w_full()
        .wrap()
        .on_edit_opt(move |s: &mut Login| match &mut s.step {
            Step::Ready(i) if i.selected == Some(id) && i.snapshot.active == Some(id) => {
                Some(&mut i.draft)
            }
            _ => None,
        })
        .on_key_preview(move |s: &mut Login, key, tx| {
            if send_shortcut == SendShortcut::CmdReturnSends && matches!(key.key, Key::Enter) {
                if key.mods.cmd && !key.mods.ctrl && !key.mods.alt {
                    s.submit_message(id, tx);
                    return true;
                }
                if !key.mods.ctrl && !key.mods.alt {
                    if let Step::Ready(i) = &mut s.step
                        && !i.draft.is_composing()
                    {
                        i.draft.insert("\n");
                    }
                    return true;
                }
            }
            if matches!(&key.key, Key::Text(t) if !t.is_empty())
                && !key.mods.cmd
                && s.inbox()
                    .and_then(|i| i.active(id))
                    .is_some_and(|c| c.can_send)
            {
                s.request(Request::Typing(id));
            }
            false
        });
        if send_shortcut == SendShortcut::ReturnSends {
            field = field.on_submit(move |s: &mut Login, tx| s.submit_message(id, tx));
        }
        let input = col()
            .key("input")
            .shrink()
            .padding(11.0)
            .min_h(44.0)
            .radius(8.0)
            .fill(Color::srgb(self.side))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(auto_grow(field, 1, 5));
        actions = actions.child(self.icon_button(
            "Send",
            "Send",
            IconKind::Send,
            true,
            false,
            !i.draft.text.trim().is_empty(),
            move |s, tx| s.submit_message(id, tx),
        ));
        bar = bar.child(if stacked {
            input.w_full()
        } else {
            input.grow(1.0)
        });
        bar = bar.child(actions);
        composer.child(bar)
    }
}
