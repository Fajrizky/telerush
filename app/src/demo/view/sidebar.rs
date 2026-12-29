use super::super::fixtures::*;
use super::super::state::*;
use super::Style;
use crate::ui::filters::{Folder, SortOrder};
use crate::ui::format::initials;
use rune::{
    Color, El, Key, LiveRegion, ScrollSpec, TextEdit, TextStyle, Tx, col, row, text, text_input,
};
use std::rc::Rc;
use telerush_fixtures::CHAT_COUNT;
use telerush_rune::icons::{self, IconKind};
use telerush_rune::settings::{Appearance, Density};

impl Style {
    pub(super) fn chat_row(self, s: &State, chat: usize, pos: usize) -> El {
        let chosen = s.last_chat == chat;
        let pinned = s.pinned.contains(&chat);
        let muted = s.muted.contains(&chat);
        let archived = s.archived.contains(&chat);
        let unread = s.message_count_unread(chat);
        let total = s.total(chat);
        let last_time = if total > 0 {
            msg_time(total - 1)
        } else {
            "Now".to_owned()
        };
        let draft = draft_snippet(s, chat);
        let preview = draft
            .as_ref()
            .map_or_else(|| chat_preview(s, chat), |d| format!("Draft: {d}"));
        let title = chat_title_for(s, chat);
        let accent_bar = col()
            .w(3.0)
            .h(if chosen { 36.0 } else { 0.0 })
            .radius(2.0)
            .fill(if chosen {
                Color::srgb(self.teal)
            } else {
                Color::TRANSPARENT
            });
        let (badge_sz, badge_rad) = if s.density == Density::Compact {
            (32.0, 9.0)
        } else {
            (36.0, 10.0)
        };
        let badge = row()
            .key("monogram")
            .size(badge_sz, badge_sz)
            .shrink()
            .radius(badge_rad)
            .center()
            .fill(Color::srgb(if chosen { self.teal } else { self.paper }))
            .border(
                if chosen { 0.0 } else { 1.0 },
                Color::srgb(if chosen { self.teal } else { self.divider }),
            )
            .child(self.name_text(initials(&title), if chosen { self.paper } else { self.ink }));
        let accessible = format!(
            "{title}{}{}{}{}{}, {last_time}, {preview}",
            if pinned { ", pinned" } else { "" },
            if muted { ", muted" } else { "" },
            if archived { ", archived" } else { "" },
            if unread > 0 {
                format!(", {unread} unread")
            } else {
                String::new()
            },
            if chosen { ", selected" } else { "" }
        );
        // Line 1: Chat Title (grow, truncate) + Timestamp (right-aligned, tnum).
        let line1 = row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                self.name_text(&title, if chosen { self.teal } else { self.ink })
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(self.small_meta_text(last_time, self.muted).key("row-time"));
        // Line 2: Preview (grow, truncate) + compact icon/badge status cluster.
        let preview_color = if draft.is_some() {
            self.teal
        } else {
            self.muted
        };
        let mut status_cluster = row().gap(4.0).center_y();
        if pinned {
            status_cluster =
                status_cluster.child(row().key("pinned-indicator").child(icons::render(
                    IconKind::Pin,
                    13.0,
                    Color::srgb(self.muted),
                )));
        }
        if muted {
            status_cluster =
                status_cluster.child(row().key("muted-indicator").child(icons::render(
                    IconKind::Mute,
                    13.0,
                    Color::srgb(self.muted),
                )));
        }
        if archived {
            status_cluster = status_cluster.child(row().key("archived-indicator").child(
                icons::render(IconKind::Archive, 13.0, Color::srgb(self.muted)),
            ));
        }
        if unread > 0 {
            status_cluster = status_cluster.child(
                row()
                    .key("unread-badge")
                    .px(5.0)
                    .py(1.0)
                    .radius(10.0)
                    .fill(Color::srgb(self.teal))
                    .child(
                        text(unread.to_string())
                            .font(
                                TextStyle::new(11.0 * self.scale, 600.0)
                                    .lh(15.0 * self.scale)
                                    .features("tnum"),
                            )
                            .color(Color::srgb(self.paper)),
                    ),
            );
        }
        if chosen {
            status_cluster =
                status_cluster.child(self.small_meta_text("✓", self.teal).key("selected"));
        }
        let line2 = row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                self.meta_text(preview, preview_color)
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(status_cluster);
        row()
            .w_full()
            .h(s.density.row_height(self.scale))
            .pl(2.0)
            .pr(10.0)
            .py(if s.density == Density::Compact {
                4.0
            } else {
                6.0
            })
            .gap(8.0)
            .center_y()
            .role("button")
            .label(accessible)
            .a11y_selected(chosen)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.05))
            .on_key(move |s: &mut State, key, tx| {
                let list = FilteredChats::from_state(s);
                match key.key {
                    Key::Down => {
                        if let Some(next_chat) = list.get(pos + 1) {
                            tx.scroll_into_view(chat_key(next_chat));
                            tx.focus_when_shown(chat_key(next_chat), true);
                        }
                        true
                    }
                    Key::Up => {
                        if pos == 0 {
                            tx.focus("search-chats", true);
                        } else if let Some(prev_chat) = list.get(pos - 1) {
                            tx.scroll_into_view(chat_key(prev_chat));
                            tx.focus_when_shown(chat_key(prev_chat), true);
                        }
                        true
                    }
                    _ => false,
                }
            })
            .on_press(move |s: &mut State, tx: &mut Tx| s.select_chat(Some(chat), tx))
            .on_secondary_press(move |s: &mut State, p, tx: &mut Tx| {
                s.open_chat_context_menu(chat, p, tx);
            })
            .child(accent_bar)
            .child(badge)
            .child(col().grow(1.0).shrink().gap(2.0).child(line1).child(line2))
    }

    pub(super) fn rail_folder_button(
        self,
        current: Folder,
        target: Folder,
        key: &'static str,
        label: &'static str,
        icon: IconKind,
        count: usize,
    ) -> El {
        let active = current == target;
        let fg = if active { self.teal } else { self.ink };
        let bar = col()
            .w(3.0)
            .h(if active { 22.0 } else { 0.0 })
            .radius(2.0)
            .fill(if active {
                Color::srgb(self.teal)
            } else {
                Color::TRANSPARENT
            });
        let accessible = if count > 0 {
            format!("{label} ({count})")
        } else {
            label.to_owned()
        };
        let mut inner = col()
            .key(key)
            .role("button")
            .label(accessible)
            .a11y_selected(active)
            .size(44.0, 44.0)
            .center()
            .radius(8.0)
            .fill(Color::srgb(if active { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.06))
            .on_press(move |s: &mut State| {
                s.folder = target;
                s.sidebar_status = None;
            })
            .child(icons::render(
                icon,
                18.0 * self.scale.min(1.2),
                Color::srgb(fg),
            ));
        if count > 0 {
            let badge_txt = if count > 99 {
                "99+".to_owned()
            } else {
                count.to_string()
            };
            inner = inner.child(
                text(badge_txt)
                    .font(TextStyle::new(10.0, 600.0).lh(12.0).features("tnum"))
                    .color(Color::srgb(if active { self.teal } else { self.muted })),
            );
        }
        row().w_full().center_y().gap(2.0).child(bar).child(inner)
    }

    pub(super) fn sidebar(self, s: &State, narrow: bool, window_width: f32) -> El {
        let filtered = Rc::new(FilteredChats::from_state(s));
        let key_list = Rc::clone(&filtered);
        let row_list = Rc::clone(&filtered);
        let version = list_version(s, &filtered);
        let search_field = text_input(
            &s.search,
            TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
        )
        .key("search-chats")
        .label("Search chats")
        .placeholder("Search chats", Color::srgb(self.muted))
        .single_line()
        .color(Color::srgb(self.ink))
        .grow(1.0)
        .shrink()
        .px(8.0)
        .on_edit(|s: &mut State| &mut s.search)
        .on_key_preview(|s: &mut State, key, tx| match key.key {
            Key::Down => {
                if let Some(first) = FilteredChats::from_state(s).get(0) {
                    tx.scroll_into_view(chat_key(first));
                    tx.focus_when_shown(chat_key(first), true);
                }
                true
            }
            Key::Escape if !s.search.text.is_empty() => {
                s.search = TextEdit::default();
                tx.focus("search-chats", true);
                true
            }
            _ => false,
        })
        .on_submit(|s: &mut State, tx| {
            if s.search.is_composing() || s.search.text.trim().is_empty() {
                return;
            }
            if let Some(first) = FilteredChats::from_state(s).get(0) {
                s.select_chat(Some(first), tx);
            }
        });
        let mut search_box = row()
            .key("search-box")
            .w_full()
            .min_h(44.0)
            .pl(10.0)
            .center_y()
            .radius(8.0)
            .fill(Color::srgb(self.paper))
            .border(1.0, Color::srgb(self.divider))
            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(
                IconKind::Search,
                15.0 * self.scale.min(1.2),
                Color::srgb(self.muted),
            ))
            .child(search_field);
        if !s.search.text.is_empty() {
            search_box = search_box.child(self.icon_button(
                "Clear search",
                "Clear search",
                IconKind::Close,
                true,
                false,
                false,
                |s: &mut State, tx: &mut Tx| {
                    s.search = TextEdit::default();
                    tx.focus("search-chats", true);
                },
            ));
        }
        let unread_count = total_unread_count(s);
        let pinned_count = s.pinned.len();
        let drafts_count = {
            let mut n = 0;
            for &c in &s.custom_chats {
                if has_draft(s, c) {
                    n += 1;
                }
            }
            for c in s.drafts.keys() {
                if *c < CHAT_COUNT && s.selected != Some(*c) && !s.drafts[c].text.trim().is_empty()
                {
                    n += 1;
                }
            }
            if let Some(sel) = s.selected
                && sel < CHAT_COUNT
                && !s.draft.text.trim().is_empty()
            {
                n += 1;
            }
            n
        };
        let archived_count = s.archived.len();
        let rail_w = if narrow { 52.0 } else { 56.0 };
        let folder_rail = col()
            .key("folder-rail")
            .w(rail_w)
            .h_full()
            .py(6.0)
            .gap(4.0)
            .fill(Color::srgb(self.side))
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .gap(4.0)
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::All,
                        "Filter all",
                        "All chats",
                        IconKind::Chats,
                        0,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Unread,
                        "Filter unread",
                        "Unread chats",
                        IconKind::Unread,
                        unread_count,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Pinned,
                        "Filter pinned",
                        "Pinned chats",
                        IconKind::Pinned,
                        pinned_count,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Drafts,
                        "Filter drafts",
                        "Draft chats",
                        IconKind::Edit,
                        drafts_count,
                    ))
                    .child(self.rail_folder_button(
                        s.folder,
                        Folder::Archived,
                        "Filter archived",
                        "Archived chats",
                        IconKind::Archive,
                        archived_count,
                    )),
            )
            .child(self.icon_button(
                "Diagnostics",
                "Resources and Diagnostics",
                IconKind::Activity,
                true,
                false,
                s.diagnostics_open,
                |s, tx| {
                    if s.diagnostics_open {
                        s.close_diagnostics(tx);
                    } else {
                        s.open_diagnostics(tx);
                    }
                },
            ))
            .child(self.icon_button(
                "Settings",
                "Settings",
                IconKind::Settings,
                true,
                false,
                s.settings_open,
                State::open_settings,
            ));
        let query_non_empty = !s.search.text.trim().is_empty();
        let empty_list_msg = if query_non_empty {
            "No matching chats."
        } else {
            match s.folder {
                Folder::All => "No chats to show.",
                Folder::Unread => "No unread chats.",
                Folder::Pinned => "No pinned chats.",
                Folder::Drafts => "No drafts.",
                Folder::Muted => "No muted chats.",
                Folder::Archived => "No archived chats.",
            }
        };
        let is_filtered = query_non_empty || s.folder != Folder::All;
        let total_chats = CHAT_COUNT + s.custom_chats.len();
        let shown = filtered.len();
        let summary_text = if is_filtered {
            format!("{shown}/{total_chats}")
        } else {
            format!("{total_chats}")
        };
        let header_actions = row()
            .gap(2.0)
            .center_y()
            .child(self.icon_button(
                "New chat",
                "New chat",
                IconKind::NewChat,
                true,
                false,
                s.new_chat_open,
                |s, tx| {
                    s.new_chat_open = !s.new_chat_open;
                    if s.new_chat_open {
                        tx.focus_when_shown("new-chat-name", true);
                    } else {
                        s.new_chat_name = TextEdit::default();
                    }
                },
            ))
            .child(self.icon_button(
                "Sort chats",
                match s.sort_order {
                    SortOrder::Recent => "Sort chats, Recent",
                    SortOrder::UnreadFirst => "Sort chats, Unread first",
                    SortOrder::NameAsc => "Sort chats, Name A-Z",
                },
                IconKind::Sort,
                true,
                false,
                s.sort_order != SortOrder::Recent,
                |s: &mut State, _| {
                    s.sort_order = s.sort_order.next();
                    s.sidebar_status = None;
                },
            ));
        let mut tool_actions = row().gap(2.0).center_y();
        if unread_count > 0 {
            tool_actions = tool_actions.child(self.icon_button(
                "Mark all read",
                "Mark all read",
                IconKind::MarkAllRead,
                true,
                false,
                false,
                |s: &mut State, _| s.mark_all_read(),
            ));
        }
        if is_filtered {
            tool_actions = tool_actions.child(self.icon_button(
                "Reset filters",
                "Reset filters",
                IconKind::Close,
                true,
                false,
                false,
                |s: &mut State, _| s.reset_filters(),
            ));
        }
        let sidebar_tools = row()
            .key("sidebar-tools")
            .w_full()
            .px(12.0)
            .pb(6.0)
            .gap(6.0)
            .center_y()
            .justify_between()
            .child(
                self.small_meta_text(summary_text, self.muted)
                    .key("summary-count")
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(tool_actions);
        let list_area = if filtered.is_empty() {
            col()
                .key("inbox")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(12.0)
                .child(
                    self.meta_text(empty_list_msg, self.muted)
                        .key("no-matching-chats")
                        .live_region(LiveRegion::Polite),
                )
        } else {
            let rows = col()
                .key("chats")
                .w_full()
                .virtual_rows(
                    filtered.len(),
                    s.density.row_height(self.scale),
                    move |_: &State, i| chat_key(key_list.get(i).unwrap_or(i)).into(),
                    move |s, i| {
                        let chat = row_list.get(i).unwrap_or(i);
                        self.chat_row(s, chat, i)
                    },
                )
                .virtual_rows_version(version);
            col()
                .key("inbox")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows)
        };
        let mut footer = col()
            .key("appearance-footer")
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(4.0)
            .child(
                row()
                    .key("Appearance")
                    .role("button")
                    .label(format!("Appearance, {}", s.appearance.name()))
                    .expanded(s.appearance_open)
                    .w_full()
                    .min_h(44.0)
                    .px(12.0)
                    .center_y()
                    .justify_between()
                    .radius(8.0)
                    .focus_ring(2.0, -2.0, Color::srgb(self.teal))
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(self.ink).alpha(0.06))
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.appearance_open = !s.appearance_open;
                        tx.focus("Appearance", true);
                    })
                    .child(self.name_text("Appearance", self.ink))
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(self.meta_text(s.appearance.name(), self.muted))
                            .child(
                                self.name_text(if s.appearance_open { "−" } else { "+" }, self.ink),
                            ),
                    ),
            );
        if s.appearance_open {
            footer = footer
                .on_escape(State::close_appearance)
                .child(self.appearance_option(s.appearance, Appearance::System))
                .child(self.appearance_option(s.appearance, Appearance::Light))
                .child(self.appearance_option(s.appearance, Appearance::Dark));
        }
        let mut pane = col()
            .key("chat-list-column")
            .h_full()
            .fill(Color::srgb(self.side))
            .child(
                row()
                    .key("sidebar-header")
                    .w_full()
                    .h(48.0)
                    .px(12.0)
                    .gap(6.0)
                    .center_y()
                    .justify_between()
                    .child(
                        text(s.folder.title())
                            .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                            .color(Color::srgb(self.ink))
                            .key("list-heading")
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    )
                    .child(header_actions),
            );
        if s.new_chat_open {
            let new_field = text_input(
                &s.new_chat_name,
                TextStyle::new(14.0 * self.scale, 400.0).lh(19.0 * self.scale),
            )
            .key("new-chat-name")
            .label("New local chat")
            .placeholder("New local chat", Color::srgb(self.muted))
            .single_line()
            .color(Color::srgb(self.ink))
            .grow(1.0)
            .shrink()
            .min_h(44.0)
            .px(10.0)
            .on_edit(|s: &mut State| &mut s.new_chat_name)
            .on_key_preview(|s: &mut State, key, tx| {
                if matches!(key.key, Key::Escape) {
                    s.cancel_new_chat(tx);
                    return true;
                }
                false
            })
            .on_submit(|s: &mut State, tx| {
                if !s.new_chat_name.is_composing() {
                    s.create_local_chat(tx);
                }
            });
            pane = pane.child(
                row()
                    .key("new-chat-row")
                    .w_full()
                    .px(12.0)
                    .pb(6.0)
                    .gap(6.0)
                    .center_y()
                    .child(
                        row()
                            .grow(1.0)
                            .shrink()
                            .min_h(44.0)
                            .radius(8.0)
                            .fill(Color::srgb(self.paper))
                            .border(1.0, Color::srgb(self.divider))
                            .focus_within_ring(2.0, 2.0, Color::srgb(self.teal))
                            .child(new_field),
                    )
                    .child(self.button(
                        "Create",
                        !s.new_chat_name.text.trim().is_empty(),
                        true,
                        State::create_local_chat,
                    )),
            );
        }
        let mut pane = pane
            .child(row().w_full().px(12.0).pb(6.0).child(search_box))
            .child(sidebar_tools);
        if let Some(status) = s.sidebar_status {
            pane = pane.child(
                self.small_meta_text(status, self.teal)
                    .key("sidebar-status")
                    .px(12.0)
                    .pb(4.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let list_col = pane
            .child(self.h_divider())
            .child(list_area)
            .child(self.h_divider())
            .child(footer);
        let list_col = if narrow {
            list_col.grow(1.0).shrink()
        } else {
            list_col.w(sidebar_list_width(s, window_width))
        };
        let combined = row()
            .key("sidebar")
            .h_full()
            .child(folder_rail)
            .child(self.v_divider())
            .child(list_col);
        if narrow {
            combined.w_full()
        } else {
            combined.w(sidebar_total_width(s, window_width))
        }
    }
}
