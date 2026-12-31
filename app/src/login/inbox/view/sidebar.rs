use super::super::super::*;
use super::super::state::{
    Inbox, chat_accessible_label, chat_key, chats_version, plain_name, topic_key,
};
use crate::ui::filters::{Folder, SortOrder};
use crate::ui::format::{format_sidebar_date, initials, now_unix};
use rune::LiveRegion;
use std::rc::Rc;
use telerush_rune::icons::{self, IconKind};
use telerush_rune::messaging::{ChatKind, ConnectionState, ForumTopic, Request};

use super::Style;

impl Style {
    pub(super) fn chat(
        self,
        inbox: &Inbox,
        index: usize,
        filtered_pos: usize,
        density: Density,
    ) -> El {
        let c = &inbox.snapshot.chats[index];
        let id = c.id;
        let chosen = !inbox.settings_open && !inbox.diagnostics_open && inbox.last_chat == Some(id);
        let title = plain_name(&c.title);
        let is_pinned = inbox.pinned.contains(&id);
        let (badge_sz, badge_r, bar_h) = if matches!(density, Density::Compact) {
            (32.0, 9.0, 30.0)
        } else {
            (36.0, 10.0, 34.0)
        };
        let accent_bar = el().w(3.0).h(bar_h).radius(2.0).fill(if chosen {
            Color::srgb(self.teal)
        } else {
            Color::TRANSPARENT
        });
        let monogram = row()
            .key("monogram")
            .size(badge_sz, badge_sz)
            .center()
            .radius(badge_r)
            .fill(Color::srgb(if chosen { self.teal } else { self.paper }))
            .border(
                1.0,
                Color::srgb(if chosen { self.teal } else { self.divider }),
            )
            .child(self.copy(
                initials(&title),
                12.0,
                600.0,
                if chosen { self.paper } else { self.ink },
            ));
        let mut line1 = row().w_full().gap(6.0).center_y().child(
            self.copy(
                &title,
                14.0,
                600.0,
                if chosen { self.teal } else { self.ink },
            )
            .grow(1.0)
            .shrink()
            .truncate(),
        );
        if matches!(c.kind, ChatKind::Forum | ChatKind::Channel) {
            line1 = line1.child(
                self.copy(c.kind.label(), 11.0, 500.0, self.muted)
                    .key("chat-kind"),
            );
        } else if c.online {
            line1 = line1.child(
                self.copy("●", 10.0, 600.0, self.teal)
                    .key("online-dot")
                    .label("Online"),
            );
        }
        if c.last_date > 0 {
            let stamp = format_sidebar_date(c.last_date, now_unix());
            line1 = line1.child(self.copy(stamp, 12.0, 400.0, self.muted).key("last-date"));
        }
        let draft_snippet = inbox.draft_text(id).map(|d| {
            let snippet: String = d.chars().take(48).collect();
            format!("Draft: {snippet}")
        });
        let (preview_body, preview_color) = if let Some(draft) = draft_snippet {
            (draft, self.teal)
        } else if c.typing {
            ("Typing…".to_owned(), self.teal)
        } else if c.last_outgoing && !c.preview.is_empty() {
            (
                format!(
                    "{} {}",
                    if c.last_read { "✓✓" } else { "✓" },
                    plain_name(&c.preview)
                ),
                self.muted,
            )
        } else {
            (plain_name(&c.preview), self.muted)
        };
        let mut line2 = row().w_full().gap(5.0).center_y().child(
            self.copy(preview_body, 13.0, 400.0, preview_color)
                .grow(1.0)
                .shrink()
                .truncate(),
        );
        if is_pinned {
            line2 = line2.child(row().key("pinned").child(icons::render(
                IconKind::Pin,
                13.0,
                Color::srgb(self.teal),
            )));
        }
        if c.muted {
            line2 = line2.child(row().key("muted").child(icons::render(
                IconKind::Mute,
                13.0,
                Color::srgb(self.muted),
            )));
        }
        if c.unread > 0 {
            line2 = line2.child(
                row()
                    .key("unread")
                    .px(6.0)
                    .min_h(18.0)
                    .center()
                    .radius(9.0)
                    .fill(Color::srgb(self.teal))
                    .child(self.copy(c.unread.to_string(), 11.0, 600.0, self.paper)),
            );
        }
        if chosen {
            line2 = line2.child(self.copy("✓", 12.0, 600.0, self.teal).key("selected"));
        }
        row()
            .w_full()
            .h(density.row_height(self.scale))
            .pl(4.0)
            .pr(12.0)
            .py(if matches!(density, Density::Compact) {
                5.0
            } else {
                8.0
            })
            .gap(8.0)
            .center_y()
            .role("button")
            .label(chat_accessible_label(c))
            .a11y_selected(chosen)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.05))
            .on_key(move |s: &mut Login, key, tx| {
                let Some(i) = s.inbox() else { return false };
                let filtered = i.filtered_chat_indices();
                let next = match key.key {
                    Key::Down => filtered_pos + 1,
                    Key::Up if filtered_pos == 0 => {
                        tx.focus("search-chats", true);
                        return true;
                    }
                    Key::Up => filtered_pos - 1,
                    _ => return false,
                };
                if let Some(&next_idx) = filtered.get(next)
                    && let Some(c) = i.snapshot.chats.get(next_idx)
                {
                    tx.scroll_into_view(chat_key(c.id));
                    tx.focus_when_shown(chat_key(c.id), true);
                }
                true
            })
            .on_press(move |s: &mut Login, tx: &mut Tx| s.select(Some(id), tx))
            .on_secondary_press(move |s: &mut Login, p, tx: &mut Tx| {
                s.open_chat_context_menu(id, p, tx);
            })
            .child(accent_bar)
            .child(monogram)
            .child(col().grow(1.0).shrink().gap(2.0).child(line1).child(line2))
    }

    pub(super) fn folder_rail(self, inbox: &Inbox, narrow: bool) -> El {
        let (unread_count, pinned_count, drafts_count, muted_count) = inbox.folder_counts();
        let rail_w = if narrow { 52.0 } else { 56.0 };
        let rail_btn = |key: &'static str,
                        label: &'static str,
                        kind: IconKind,
                        count: usize,
                        selected: bool,
                        action: fn(&mut Login, &mut Tx)| {
            let fg = if selected { self.teal } else { self.muted };
            let bar = el().w(3.0).h(24.0).radius(2.0).fill(if selected {
                Color::srgb(self.teal)
            } else {
                Color::TRANSPARENT
            });
            let mut inner =
                col()
                    .center()
                    .gap(1.0)
                    .child(icons::render(kind, 18.0, Color::srgb(fg)));
            if count > 0 {
                inner = inner.child(self.copy(
                    if count > 99 {
                        "99+".to_owned()
                    } else {
                        count.to_string()
                    },
                    11.0,
                    600.0,
                    if selected { self.teal } else { self.ink },
                ));
            }
            let accessible = if count > 0 {
                format!("{label} ({count})")
            } else {
                label.to_owned()
            };
            row()
                .w_full()
                .min_h(44.0)
                .center_y()
                .gap(2.0)
                .child(bar)
                .child(
                    row()
                        .key(key)
                        .role("button")
                        .label(accessible)
                        .a11y_selected(selected)
                        .grow(1.0)
                        .min_h(44.0)
                        .center()
                        .radius(8.0)
                        .fill(if selected {
                            Color::srgb(self.selected)
                        } else {
                            Color::TRANSPARENT
                        })
                        .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                        .focusable(true)
                        .tab_always(true)
                        .press_on_return()
                        .hover(Color::srgb(self.ink).alpha(0.06))
                        .on_press(action)
                        .child(inner),
                )
        };
        col()
            .key("folder-rail")
            .w(rail_w)
            .h_full()
            .py(6.0)
            .pr(4.0)
            .gap(4.0)
            .fill(Color::srgb(self.side))
            .child(rail_btn(
                "Filter all",
                "All",
                IconKind::Chats,
                0,
                inbox.folder == Folder::All,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::All;
                    }
                },
            ))
            .child(rail_btn(
                "Filter unread",
                "Unread",
                IconKind::Unread,
                unread_count,
                inbox.folder == Folder::Unread,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Unread;
                    }
                },
            ))
            .child(rail_btn(
                "Filter pinned",
                "Pinned",
                IconKind::Pinned,
                pinned_count,
                inbox.folder == Folder::Pinned,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Pinned;
                    }
                },
            ))
            .child(rail_btn(
                "Filter drafts",
                "Drafts",
                IconKind::Edit,
                drafts_count,
                inbox.folder == Folder::Drafts,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Drafts;
                    }
                },
            ))
            .child(rail_btn(
                "Filter muted",
                "Muted",
                IconKind::Mute,
                muted_count,
                inbox.folder == Folder::Muted,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Muted;
                    }
                },
            ))
            .child(rail_btn(
                "Filter archived",
                "Archived",
                IconKind::Archive,
                inbox.snapshot.chats.iter().filter(|c| c.archived).count(),
                inbox.folder == Folder::Archived,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.folder = Folder::Archived;
                    }
                    s.request(Request::LoadArchive);
                },
            ))
            .child(col().grow(1.0).min_h(0.0))
            .child(
                self.icon_button(
                    "Diagnostics",
                    "Resources and Diagnostics",
                    IconKind::Activity,
                    false,
                    inbox.diagnostics_open,
                    true,
                    Login::toggle_diagnostics,
                )
                .w_full(),
            )
            .child(
                self.icon_button(
                    "Settings",
                    "Settings",
                    IconKind::Settings,
                    false,
                    inbox.settings_open,
                    true,
                    Login::shortcut_settings,
                )
                .w_full(),
            )
    }

    pub(super) fn sidebar(
        self,
        inbox: &Inbox,
        narrow: bool,
        list_w: f32,
        settings: AppConfig,
    ) -> El {
        let snapshot = &inbox.snapshot;
        let query_active = !inbox.search.text.trim().is_empty();
        let filtered_indices = inbox.filtered_chat_indices();
        let filtered_ids: Vec<i64> = filtered_indices
            .iter()
            .map(|&idx| snapshot.chats[idx].id)
            .collect();
        let search_field = text_input(
            &inbox.search,
            TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
        )
        .key("search-chats")
        .label("Search chats")
        .placeholder("Search chats", Color::srgb(self.muted))
        .single_line()
        .color(Color::srgb(self.ink))
        .w_full()
        .on_edit_opt(|s: &mut Login| match &mut s.step {
            Step::Ready(i) => Some(&mut i.search),
            _ => None,
        })
        .on_escape(|s: &mut Login, tx| {
            if let Step::Ready(i) = &mut s.step
                && !i.search.text.is_empty()
            {
                i.search.text.clear();
                tx.focus("search-chats", true);
            }
        })
        .on_key_preview(|s: &mut Login, key, tx| {
            if matches!(key.key, Key::Down)
                && let Some(i) = s.inbox()
                && let Some(&first_idx) = i.filtered_chat_indices().first()
                && let Some(c) = i.snapshot.chats.get(first_idx)
            {
                tx.scroll_into_view(chat_key(c.id));
                tx.focus_when_shown(chat_key(c.id), true);
                return true;
            }
            false
        })
        .on_submit(|s: &mut Login, tx| {
            if let Some(i) = s.inbox()
                && !i.search.is_composing()
            {
                let query = i.search.text.trim().to_owned();
                if query.is_empty() {
                    return;
                }
                if i.global_search_open {
                    s.request(Request::GlobalSearch(query));
                } else if let Some(&first_idx) = i.filtered_chat_indices().first()
                    && let Some(c) = i.snapshot.chats.get(first_idx)
                {
                    let id = c.id;
                    s.select(Some(id), tx);
                }
            }
        });
        let mut search_box = row()
            .key("search-box")
            .w_full()
            .min_h(44.0)
            .pl(10.0)
            .pr(if inbox.search.text.is_empty() {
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
        if !inbox.search.text.is_empty() {
            search_box = search_box.child(self.icon_button(
                "Clear search",
                "Clear search",
                IconKind::Close,
                false,
                false,
                true,
                |s, tx| {
                    if let Step::Ready(i) = &mut s.step {
                        i.search.text.clear();
                        tx.focus("search-chats", true);
                    }
                },
            ));
        }
        let search_row = row()
            .key("search-wrap")
            .w_full()
            .px(12.0)
            .pb(6.0)
            .gap(6.0)
            .center_y()
            .child(row().grow(1.0).shrink().child(search_box))
            .child(self.button_with_key(
                "global-search-toggle",
                if inbox.global_search_open {
                    "Chats"
                } else {
                    "Messages"
                },
                true,
                |s, tx| {
                    let closing = if let Step::Ready(i) = &mut s.step {
                        i.global_search_open = !i.global_search_open;
                        tx.focus("search-chats", true);
                        !i.global_search_open
                    } else {
                        false
                    };
                    if closing {
                        s.request(Request::ClearGlobalSearch);
                    } else if let Some(q) = s
                        .inbox()
                        .map(|i| i.search.text.trim().to_owned())
                        .filter(|q| !q.is_empty())
                    {
                        s.request(Request::GlobalSearch(q));
                    }
                },
            ));
        let total = snapshot.chats.len();
        let shown = filtered_indices.len();
        let filtered_active = query_active || inbox.folder != Folder::All;
        let summary_text = if filtered_active {
            format!("{shown}/{total}")
        } else {
            total.to_string()
        };
        let header_row = row()
            .key("sidebar-header")
            .w_full()
            .h(48.0)
            .px(12.0)
            .gap(6.0)
            .justify_between()
            .center_y()
            .child(
                self.copy(inbox.folder.title(), 16.0, 650.0, self.ink)
                    .key("list-heading")
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(self.button_with_key("new-chat-btn", "New", true, |s, tx| {
                let closing = if let Step::Ready(i) = &mut s.step {
                    i.new_chat_open = !i.new_chat_open;
                    if i.new_chat_open {
                        tx.focus_when_shown("new-chat-input", true);
                        false
                    } else {
                        i.new_chat_query.text.clear();
                        true
                    }
                } else {
                    false
                };
                if closing {
                    s.request(Request::ClearContactSearch);
                }
            }))
            .child(self.icon_button(
                "Sort chats",
                inbox.sort.label(),
                IconKind::Sort,
                false,
                inbox.sort != SortOrder::Recent,
                true,
                |s, _| {
                    if let Step::Ready(i) = &mut s.step {
                        i.sort = i.sort.next();
                    }
                },
            ));
        let mut tools_row = row()
            .key("sidebar-tools")
            .w_full()
            .px(12.0)
            .pb(6.0)
            .gap(6.0)
            .justify_between()
            .center_y()
            .child(
                self.copy(summary_text, 12.0, 400.0, self.muted)
                    .key("summary-count")
                    .grow(1.0)
                    .shrink()
                    .truncate()
                    .live_region(LiveRegion::Polite),
            );
        if filtered_active {
            tools_row = tools_row.child(self.icon_button(
                "Reset filters",
                "Reset filters",
                IconKind::Close,
                false,
                false,
                true,
                |s, tx| {
                    if let Step::Ready(i) = &mut s.step {
                        i.search.text.clear();
                        i.folder = Folder::All;
                        tx.focus("search-chats", true);
                    }
                },
            ));
        }
        let chats_ver = chats_version(inbox, &filtered_indices);
        let filtered_rc = Rc::new(filtered_indices);
        let row_indices_for_key = Rc::clone(&filtered_rc);
        let row_indices_for_view = Rc::clone(&filtered_rc);
        let list = col()
            .key("chat-rows")
            .w_full()
            .virtual_rows(
                filtered_rc.len(),
                settings.density.row_height(self.scale),
                move |s: &Login, pos| {
                    let i = s.inbox().unwrap();
                    let idx = row_indices_for_key[pos];
                    chat_key(i.snapshot.chats[idx].id).into()
                },
                move |s, pos| {
                    let i = s.inbox().unwrap();
                    let idx = row_indices_for_view[pos];
                    self.chat(i, idx, pos, settings.density)
                },
            )
            .virtual_rows_version((
                self.paper,
                self.scale.to_bits(),
                inbox.folder as u8,
                inbox.sort as u8,
                inbox.settings_open,
                inbox.diagnostics_open,
                settings.density as u8,
                filtered_ids,
                chats_ver,
            ));
        let mut list_col = col()
            .key("chat-list-col")
            .h_full()
            .fill(Color::srgb(self.side))
            .child(header_row);
        if snapshot.connection != ConnectionState::Ready {
            list_col = list_col.child(
                row()
                    .key("connection-banner")
                    .w_full()
                    .px(12.0)
                    .py(6.0)
                    .fill(Color::srgb(self.selected))
                    .child(
                        self.copy(snapshot.connection.label(), 12.0, 600.0, self.teal)
                            .live_region(LiveRegion::Polite),
                    ),
            );
        }
        if inbox.new_chat_open {
            let mut panel = col()
                .key("new-chat-panel")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(6.0)
                .fill(Color::srgb(self.paper))
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text_input(
                                &inbox.new_chat_query,
                                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
                            )
                            .key("new-chat-input")
                            .label("Search contacts or @username")
                            .placeholder("Name or @username", Color::srgb(self.muted))
                            .single_line()
                            .grow(1.0)
                            .shrink()
                            .color(Color::srgb(self.ink))
                            .on_edit_opt(|s: &mut Login| match &mut s.step {
                                Step::Ready(i) => Some(&mut i.new_chat_query),
                                _ => None,
                            })
                            .on_submit(|s: &mut Login, _| {
                                if let Some(q) =
                                    s.inbox().map(|i| i.new_chat_query.text.trim().to_owned())
                                    && !q.is_empty()
                                {
                                    s.request(Request::SearchContacts(q));
                                }
                            }),
                        )
                        .child(
                            self.button_with_key("new-chat-cancel", "Close", true, |s, _| {
                                if let Step::Ready(i) = &mut s.step {
                                    i.new_chat_open = false;
                                    i.new_chat_query.text.clear();
                                }
                                s.request(Request::ClearContactSearch);
                            }),
                        ),
                );
            if snapshot.searching_contacts {
                panel = panel.child(self.hint("Searching contacts…").key("contact-status"));
            } else if snapshot.contact_results.is_empty() {
                panel = panel.child(
                    self.hint("Type a contact name or @username and press Enter.")
                        .key("contact-status"),
                );
            } else {
                for hit in &snapshot.contact_results {
                    let chat_id = hit.chat_id;
                    let user_id = hit.user_id;
                    let label = if hit.username.is_empty() {
                        plain_name(&hit.title)
                    } else {
                        format!(
                            "{} (@{})",
                            plain_name(&hit.title),
                            plain_name(&hit.username)
                        )
                    };
                    panel = panel.child(
                        row()
                            .key(format!("contact-hit-{chat_id}-{user_id}"))
                            .role("button")
                            .label(label.clone())
                            .w_full()
                            .min_h(36.0)
                            .px(10.0)
                            .center_y()
                            .radius(6.0)
                            .fill(Color::srgb(self.side))
                            .focusable(true)
                            .press_on_return()
                            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                            .on_press(move |s: &mut Login, tx: &mut Tx| {
                                if let Step::Ready(i) = &mut s.step {
                                    i.new_chat_open = false;
                                    i.new_chat_query.text.clear();
                                }
                                s.request(Request::ClearContactSearch);
                                if chat_id != 0 {
                                    s.select(Some(chat_id), tx);
                                } else {
                                    s.request(Request::OpenUser(user_id));
                                }
                            })
                            .child(self.copy(label, 13.0, 500.0, self.ink).truncate()),
                    );
                }
            }
            list_col = list_col.child(panel).child(self.hline());
        }
        if !inbox.account_open {
            list_col = list_col.child(search_row);
            if inbox.global_search_open {
                let mut results = col()
                    .key("global-search-results")
                    .grow(1.0)
                    .min_h(96.0)
                    .w_full()
                    .px(12.0)
                    .py(6.0)
                    .gap(4.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    });
                if snapshot.searching_global {
                    results = results.child(self.hint("Searching messages…").key("gsearch-status"));
                } else if snapshot.global_search_results.is_empty() {
                    results = results.child(
                        self.hint("Press Enter to search messages across all chats.")
                            .key("gsearch-status"),
                    );
                } else {
                    for hit in &snapshot.global_search_results {
                        let chat_id = hit.chat_id;
                        let message_id = hit.message_id;
                        results = results.child(
                            col()
                                .key(format!("gsearch-{}-{}", hit.chat_id, hit.message_id))
                                .role("button")
                                .label(format!(
                                    "{}: {}",
                                    plain_name(&hit.chat_title),
                                    plain_name(&hit.snippet)
                                ))
                                .w_full()
                                .px(10.0)
                                .py(8.0)
                                .gap(2.0)
                                .radius(8.0)
                                .fill(Color::srgb(self.paper))
                                .border(1.0, Color::srgb(self.divider))
                                .focusable(true)
                                .press_on_return()
                                .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                                .on_press(move |s: &mut Login, tx: &mut Tx| {
                                    if let Step::Ready(i) = &mut s.step {
                                        i.global_search_open = false;
                                    }
                                    s.jump_to_message(chat_id, message_id, tx);
                                })
                                .child(
                                    self.copy(plain_name(&hit.chat_title), 13.0, 600.0, self.teal)
                                        .truncate(),
                                )
                                .child(
                                    self.copy(
                                        format!(
                                            "{}: {}",
                                            plain_name(&hit.sender),
                                            plain_name(&hit.snippet)
                                        ),
                                        13.0,
                                        400.0,
                                        self.ink,
                                    )
                                    .truncate(),
                                ),
                        );
                    }
                }
                list_col = list_col.child(self.hline()).child(results);
            } else {
                list_col = list_col.child(tools_row).child(self.hline()).child(
                    col()
                        .key("chat-list")
                        .grow(1.0)
                        .min_h(96.0)
                        .w_full()
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(list),
                );
            }
            if filtered_rc.is_empty() && query_active {
                list_col = list_col.child(
                    self.hint("No matching chats.")
                        .key("chat-status")
                        .padding(12.0)
                        .live_region(LiveRegion::Polite),
                );
            } else if filtered_rc.is_empty() && inbox.folder != Folder::All {
                let empty_msg = match inbox.folder {
                    Folder::Unread => "No unread chats.",
                    Folder::Pinned => "No pinned chats.",
                    Folder::Drafts => "No drafts.",
                    Folder::Muted => "No muted chats.",
                    Folder::Archived => "No archived chats.",
                    Folder::All => "No chats to show.",
                };
                list_col = list_col.child(
                    self.hint(empty_msg)
                        .key("chat-status")
                        .padding(12.0)
                        .live_region(LiveRegion::Polite),
                );
            } else if snapshot.loading_chats || snapshot.chats.is_empty() {
                list_col = list_col.child(
                    self.hint(if snapshot.loading_chats {
                        "Loading chats…"
                    } else {
                        "No chats to show."
                    })
                    .key("chat-status")
                    .padding(12.0),
                );
            }
        } else {
            list_col = list_col.child(col().grow(1.0).min_h(0.0));
        }
        if snapshot.more_chats || snapshot.chats.is_empty() {
            list_col = list_col.child(
                self.button("Load more chats", !snapshot.loading_chats, |s, _| {
                    s.request(Request::MoreChats)
                })
                .w_full(),
            );
        }
        let on = snapshot.notifications;
        let account_toggle = row()
            .key("Account")
            .role("button")
            .label("Account")
            .w_full()
            .min_h(44.0)
            .px(12.0)
            .center_y()
            .radius(8.0)
            .fill(Color::TRANSPARENT)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.08))
            .expanded(inbox.account_open)
            .on_press(|s: &mut Login, tx: &mut Tx| {
                if let Step::Ready(i) = &mut s.step {
                    i.account_open = !i.account_open;
                    tx.focus("Account", true);
                }
            })
            .child(self.copy("Account", 14.0, 600.0, self.ink).grow(1.0))
            .child(self.copy(
                if inbox.account_open { "−" } else { "+" },
                14.0,
                600.0,
                self.muted,
            ));
        let mut account = col()
            .key("account")
            .w_full()
            .max_h(320.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(8.0)
            .child(account_toggle);
        if inbox.account_open {
            account = account
                .on_escape(Login::close_account)
                .child(
                    self.button_with_key("saved-messages-btn", "Saved Messages", true, |s, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.account_open = false;
                        }
                        s.request(Request::OpenSavedMessages);
                    })
                    .w_full(),
                )
                .child(
                    self.button(
                        if on {
                            "Notifications: on"
                        } else {
                            "Notifications: off"
                        },
                        true,
                        move |s, _| s.request(Request::Notifications(!on)),
                    )
                    .w_full(),
                )
                .child(
                    self.button_with_key(
                        "Appearance",
                        settings.appearance.label(),
                        true,
                        Login::cycle_appearance,
                    )
                    .w_full(),
                )
                .child(self.button("Log out", true, |s, _| s.logout()).w_full());
            if on {
                account = account.child(
                    self.hint("Allow Script Editor in System Settings > Notifications. Alerts hide message details.")
                        .key("notification-help")
                        .px(8.0),
                );
            }
        }
        let list_col = list_col.child(self.hline()).child(account);
        let list_col = if narrow {
            list_col.grow(1.0).shrink()
        } else {
            list_col.w(list_w)
        };
        let sidebar = row()
            .key("sidebar")
            .h_full()
            .child(self.folder_rail(inbox, narrow))
            .child(self.vline())
            .child(list_col);
        if narrow { sidebar.w_full() } else { sidebar }
    }

    pub(super) fn topic_row(
        self,
        chat_id: i64,
        topic: &ForumTopic,
        pos: usize,
        topic_ids: Rc<Vec<i64>>,
        draft: Option<&str>,
    ) -> El {
        let tid = topic.thread_id;
        let mut badge_parts = Vec::new();
        if topic.is_general {
            badge_parts.push("General");
        }
        if topic.closed {
            badge_parts.push("Closed");
        }
        if topic.pinned {
            badge_parts.push("Pinned");
        }
        let mut line1 = row().w_full().gap(6.0).center_y().child(
            self.copy(plain_name(&topic.name), 14.0, 600.0, self.ink)
                .grow(1.0)
                .shrink()
                .truncate(),
        );
        if !badge_parts.is_empty() {
            line1 = line1.child(self.copy(badge_parts.join(" · "), 11.0, 500.0, self.muted));
        }
        if topic.last_date > 0 {
            line1 = line1.child(self.copy(
                format_sidebar_date(topic.last_date, now_unix()),
                12.0,
                400.0,
                self.muted,
            ));
        }
        let (preview_text, preview_color) = if let Some(d) = draft {
            let snippet: String = d.chars().take(48).collect();
            (format!("Draft: {snippet}"), self.teal)
        } else if topic.preview.is_empty() {
            ("No messages yet.".to_owned(), self.muted)
        } else {
            (plain_name(&topic.preview), self.muted)
        };
        let mut line2 = row().w_full().gap(6.0).center_y().child(
            self.copy(preview_text, 13.0, 400.0, preview_color)
                .grow(1.0)
                .shrink()
                .truncate(),
        );
        if topic.unread > 0 {
            line2 = line2.child(
                row()
                    .key("topic-unread")
                    .px(6.0)
                    .min_h(18.0)
                    .center()
                    .radius(9.0)
                    .fill(Color::srgb(self.teal))
                    .child(self.copy(topic.unread.to_string(), 11.0, 600.0, self.paper)),
            );
        }
        col()
            .key(topic_key(chat_id, tid))
            .role("button")
            .label(format!("Open topic {}", plain_name(&topic.name)))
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
            .on_key(move |_: &mut Login, key, tx| {
                let next = match key.key {
                    Key::Down => pos + 1,
                    Key::Up if pos == 0 => {
                        tx.focus("topic-search", true);
                        return true;
                    }
                    Key::Up => pos - 1,
                    _ => return false,
                };
                if let Some(&next_tid) = topic_ids.get(next) {
                    tx.scroll_into_view(topic_key(chat_id, next_tid));
                    tx.focus_when_shown(topic_key(chat_id, next_tid), true);
                }
                true
            })
            .on_press(move |s: &mut Login, tx: &mut Tx| s.open_topic(chat_id, tid, tx))
            .on_secondary_press(move |s: &mut Login, p, tx: &mut Tx| {
                s.open_topic_context_menu(chat_id, tid, p, tx);
            })
            .child(line1)
            .child(line2)
    }
}
