use super::super::fixtures::*;
use super::super::state::*;
use super::Style;
use crate::ui::format::format_bytes;
use rune::{Color, El, LiveRegion, ScrollSpec, TextStyle, col, row, text};
use telerush_fixtures::{CHAT_COUNT, MAX_WINDOW, MESSAGES_PER_CHAT as HISTORY};
use telerush_rune::diagnostics::{self};
use telerush_rune::icons::IconKind;
use telerush_rune::settings::{Appearance, Density, SendShortcut, SidebarWidth, TextScale};

impl Style {
    pub(super) fn settings_option<T: Copy + PartialEq + 'static>(
        self,
        key: String,
        label: &'static str,
        current: T,
        choice: T,
        on_select: impl Fn(&mut State, T) + 'static,
    ) -> El {
        let chosen = current == choice;
        let fg = if chosen { self.teal } else { self.ink };
        let mut opt = row()
            .key(key)
            .role("button")
            .label(label)
            .a11y_selected(chosen)
            .min_h(44.0)
            .min_w(44.0)
            .px(14.0)
            .center_y()
            .gap(8.0)
            .radius(8.0)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .border(
                1.0,
                Color::srgb(if chosen { self.teal } else { self.divider }),
            )
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.06))
            .on_press(move |s: &mut State| {
                s.settings_status = None;
                on_select(s, choice);
                s.save_settings();
            })
            .child(self.name_text(label, fg));
        if chosen {
            opt = opt.child(self.name_text("✓", self.teal));
        }
        opt
    }

    pub(super) fn diagnostics_row(self, label: &'static str, value: String) -> El {
        col().w_full().child(
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .justify_between()
                .child(self.meta_text(label, self.muted))
                .child(self.tabular_meta_text(value, self.ink)),
        )
    }

    pub(super) fn diagnostics_view(self, s: &State, pane_width: f32) -> El {
        let diag = &s.diagnostics;
        let latest = diag.latest();
        let sys = diag.sys();
        let cpu_values: Vec<f32> = diag.samples().iter().map(|sm| sm.cpu_pct).collect();
        let has_footprint = latest.and_then(|l| l.footprint_bytes).is_some();
        let mem_values: Vec<f32> = diag
            .samples()
            .iter()
            .filter_map(|sm| {
                if has_footprint {
                    sm.footprint_bytes.map(|b| b as f32 / (1024.0 * 1024.0))
                } else {
                    Some(sm.rss_kib as f32 / 1024.0)
                }
            })
            .collect();
        let cpu_text = latest.map_or_else(
            || "Not sampled".to_owned(),
            |l| format!("{:.1}%", l.cpu_pct),
        );
        let rss_bytes = latest.map_or(0, |l| l.rss_kib.saturating_mul(1024));
        let peak_rss_bytes = diag.peak_rss_kib().saturating_mul(1024);
        let rss_text = if latest.is_some() {
            diagnostics::format_bytes_short(rss_bytes)
        } else {
            "Not sampled".to_owned()
        };
        let fp_text = latest
            .and_then(|l| l.footprint_bytes)
            .map_or_else(|| "Unavailable".to_owned(), diagnostics::format_bytes_short);
        let peak_fp_text = diag
            .peak_footprint_bytes()
            .map_or_else(|| "Unavailable".to_owned(), diagnostics::format_bytes_short);
        let mem_card_title = if has_footprint {
            "Memory (footprint)"
        } else {
            "Memory (RSS)"
        };
        let mem_primary_text = if has_footprint {
            fp_text.clone()
        } else {
            rss_text.clone()
        };
        let mem_subtitle = if has_footprint {
            format!("Peak {peak_fp_text} · RSS {rss_text}")
        } else {
            format!(
                "Footprint unavailable · Peak RSS {}",
                diagnostics::format_bytes_short(peak_rss_bytes)
            )
        };
        let total_ram_text = sys
            .total_ram_bytes
            .map_or_else(|| "Unavailable".to_owned(), diagnostics::format_bytes_short);
        let mem_max_hint = sys
            .total_ram_bytes
            .map(|b| (b / (1024 * 1024)).max(1) as f32)
            .unwrap_or_else(|| {
                let peak = if has_footprint {
                    diag.peak_footprint_bytes().unwrap_or(0) as f32 / (1024.0 * 1024.0)
                } else {
                    diag.peak_rss_kib() as f32 / 1024.0
                };
                peak.max(64.0)
            });
        let two_col = pane_width >= 560.0;
        let spark_fill = Color::srgb(self.teal).alpha(0.16);
        let spark_stroke = Color::srgb(self.teal);
        let cpu_card = col()
            .key("diag-cpu-card")
            .shrink()
            .padding(14.0)
            .gap(8.0)
            .radius(12.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(self.name_text("CPU", self.ink))
                    .child(self.tabular_meta_text(cpu_text.clone(), self.teal)),
            )
            .child(self.small_meta_text(
                format!("{} cores · PID {}", sys.cores, diag.pid()),
                self.muted,
            ))
            .child(diagnostics::sparkline(
                &cpu_values,
                100.0,
                spark_stroke,
                spark_fill,
                56.0,
            ));
        let mem_card = col()
            .key("diag-mem-card")
            .shrink()
            .padding(14.0)
            .gap(8.0)
            .radius(12.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(self.name_text(mem_card_title, self.ink))
                    .child(self.tabular_meta_text(
                        format!("{mem_primary_text} / {total_ram_text}"),
                        self.teal,
                    )),
            )
            .child(self.small_meta_text(mem_subtitle, self.muted))
            .child(diagnostics::sparkline(
                &mem_values,
                mem_max_hint,
                spark_stroke,
                spark_fill,
                56.0,
            ));
        let cards = if two_col {
            row()
                .w_full()
                .gap(12.0)
                .child(cpu_card.grow(1.0))
                .child(mem_card.grow(1.0))
        } else {
            col()
                .w_full()
                .gap(12.0)
                .child(cpu_card.w_full())
                .child(mem_card.w_full())
        };
        let live_label = if s.diagnostics_paused {
            "Paused"
        } else {
            "Live (2s)"
        };
        let live_color = if s.diagnostics_paused {
            self.muted
        } else {
            self.teal
        };
        let mut header_row = row().w_full().px(16.0).py(10.0).gap(8.0).center_y().child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(
                    text("Resources & Diagnostics")
                        .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                        .color(Color::srgb(self.ink))
                        .key("diagnostics-title"),
                )
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            self.small_meta_text(format!("up {}", diag.uptime_text()), self.muted)
                                .key("diagnostics-uptime"),
                        )
                        .child(
                            self.small_meta_text(live_label, live_color)
                                .key("diagnostics-live-badge")
                                .live_region(LiveRegion::Polite),
                        ),
                ),
        );
        if let Some(status) = s.diagnostics_status {
            header_row = header_row.child(
                self.small_meta_text(status, self.teal)
                    .key("diagnostics-status")
                    .live_region(LiveRegion::Polite),
            );
        }
        let toggle_text = if s.diagnostics_paused {
            "Resume"
        } else {
            "Pause"
        };
        let toggle_a11y = if s.diagnostics_paused {
            "Resume live updates"
        } else {
            "Pause live updates"
        };
        header_row = header_row
            .child(
                row()
                    .key("Toggle diagnostics live")
                    .role("button")
                    .label(toggle_a11y)
                    .min_h(44.0)
                    .min_w(44.0)
                    .px(10.0)
                    .center()
                    .radius(8.0)
                    .border(1.0, Color::srgb(self.divider))
                    .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(self.ink).alpha(0.06))
                    .on_press(|s: &mut State| s.toggle_diagnostics_live())
                    .child(self.name_text(toggle_text, self.ink)),
            )
            .child(self.icon_button(
                "Refresh diagnostics",
                "Refresh diagnostics",
                IconKind::Retry,
                true,
                false,
                false,
                |s, _| s.refresh_diagnostics(),
            ))
            .child(self.icon_button(
                "Close diagnostics",
                "Close diagnostics",
                IconKind::Close,
                true,
                true,
                false,
                State::close_diagnostics,
            ));
        let header = col()
            .key("diagnostics-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(header_row)
            .child(self.h_divider());
        let mut body = col()
            .key("diagnostics-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(16.0)
            .gap(12.0)
            .child(cards);
        if let (Some(used), Some(total)) = (sys.disk_used_bytes, sys.disk_total_bytes)
            && total > 0
        {
            let free = total.saturating_sub(used);
            let ratio = (used as f64 / total as f64).clamp(0.0, 1.0) as f32;
            body = body.child(
                col()
                    .key("diag-disk-card")
                    .w_full()
                    .padding(14.0)
                    .gap(8.0)
                    .radius(12.0)
                    .fill(Color::srgb(self.side))
                    .border(1.0, Color::srgb(self.divider))
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .justify_between()
                            .child(self.name_text(
                                format!("Disk {} free", diagnostics::format_bytes_short(free)),
                                self.ink,
                            ))
                            .child(self.tabular_meta_text(
                                format!(
                                    "{} / {}",
                                    diagnostics::format_bytes_short(used),
                                    diagnostics::format_bytes_short(total)
                                ),
                                self.muted,
                            )),
                    )
                    .child(diagnostics::usage_bar(
                        ratio,
                        Color::srgb(self.divider),
                        Color::srgb(self.teal),
                    )),
            );
        }
        let active_msgs = s.selected.map_or(0, |c| {
            let end = s.total(c) - s.page * MAX_WINDOW;
            end - end.saturating_sub(MAX_WINDOW)
        });
        let drafts_count = s
            .drafts
            .values()
            .filter(|d| !d.text.trim().is_empty())
            .count()
            + usize::from(!s.draft.text.trim().is_empty());
        let table = col()
            .key("diag-table")
            .w_full()
            .radius(12.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(self.diagnostics_row("Process", "TeleRush Rune (Demo)".to_owned()))
            .child(self.h_divider())
            .child(self.diagnostics_row("CPU", cpu_text))
            .child(self.h_divider())
            .child(self.diagnostics_row("Physical footprint", fp_text))
            .child(self.h_divider())
            .child(self.diagnostics_row("Peak footprint", peak_fp_text))
            .child(self.h_divider())
            .child(self.diagnostics_row(
                "Resident (RSS)",
                format!(
                    "{rss_text} (peak {})",
                    diagnostics::format_bytes_short(peak_rss_bytes)
                ),
            ))
            .child(self.h_divider())
            .child(self.diagnostics_row("Physical memory", total_ram_text))
            .child(self.h_divider())
            .child(self.diagnostics_row("Samples", diag.sample_count().to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row("Chats", (CHAT_COUNT + s.custom_chats.len()).to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row("Active window messages", active_msgs.to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row("Drafts", drafts_count.to_string()))
            .child(self.h_divider())
            .child(self.diagnostics_row(
                "Pinned / Muted / Archived",
                format!(
                    "{} / {} / {}",
                    s.pinned.len(),
                    s.muted.len(),
                    s.archived.len()
                ),
            ))
            .child(self.h_divider())
            .child(self.diagnostics_row(
                "Active config",
                format!(
                    "{} · {} · {} · {}",
                    s.appearance.name(),
                    s.text_size.name(),
                    s.density.name(),
                    s.sidebar_width.name()
                ),
            ));
        body = body.child(table);
        col()
            .key("diagnostics")
            .grow(1.0)
            .shrink()
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_diagnostics)
            .child(header)
            .child(body)
    }

    pub(super) fn settings_view(self, s: &State) -> El {
        let header = col()
            .key("settings-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(
                row()
                    .w_full()
                    .px(16.0)
                    .py(10.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .child(
                        text("Settings")
                            .font(TextStyle::new(18.0 * self.scale, 650.0).lh(24.0 * self.scale))
                            .color(Color::srgb(self.ink))
                            .key("settings-title"),
                    )
                    .child(self.icon_button(
                        "Done",
                        "Done",
                        IconKind::Close,
                        true,
                        true,
                        false,
                        State::close_settings,
                    )),
            )
            .child(self.h_divider());
        let body = col()
            .key("settings-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(16.0)
            .gap(16.0)
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Appearance", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-appearance-System".into(),
                                "System",
                                s.appearance,
                                Appearance::System,
                                |s, v| s.appearance = v,
                            ))
                            .child(self.settings_option(
                                "settings-appearance-Light".into(),
                                "Light",
                                s.appearance,
                                Appearance::Light,
                                |s, v| s.appearance = v,
                            ))
                            .child(self.settings_option(
                                "settings-appearance-Dark".into(),
                                "Dark",
                                s.appearance,
                                Appearance::Dark,
                                |s, v| s.appearance = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Text size", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-text-Small".into(),
                                "Small",
                                s.text_size,
                                TextScale::Small,
                                |s, v| s.text_size = v,
                            ))
                            .child(self.settings_option(
                                "settings-text-Default".into(),
                                "Default",
                                s.text_size,
                                TextScale::Default,
                                |s, v| s.text_size = v,
                            ))
                            .child(self.settings_option(
                                "settings-text-Large".into(),
                                "Large",
                                s.text_size,
                                TextScale::Large,
                                |s, v| s.text_size = v,
                            ))
                            .child(self.settings_option(
                                "settings-text-Extra Large".into(),
                                "Extra Large",
                                s.text_size,
                                TextScale::ExtraLarge,
                                |s, v| s.text_size = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Message density", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-density-Comfortable".into(),
                                "Comfortable",
                                s.density,
                                Density::Comfortable,
                                |s, v| s.density = v,
                            ))
                            .child(self.settings_option(
                                "settings-density-Compact".into(),
                                "Compact",
                                s.density,
                                Density::Compact,
                                |s, v| s.density = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Sidebar width", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-width-Compact".into(),
                                "Compact (240 pt)",
                                s.sidebar_width,
                                SidebarWidth::Compact,
                                |s, v| s.sidebar_width = v,
                            ))
                            .child(self.settings_option(
                                "settings-width-Standard".into(),
                                "Standard (280 pt)",
                                s.sidebar_width,
                                SidebarWidth::Standard,
                                |s, v| s.sidebar_width = v,
                            ))
                            .child(self.settings_option(
                                "settings-width-Wide".into(),
                                "Wide (340 pt)",
                                s.sidebar_width,
                                SidebarWidth::Wide,
                                |s, v| s.sidebar_width = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(self.name_text("Send shortcut", self.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .flex_wrap()
                            .child(self.settings_option(
                                "settings-send-Return".into(),
                                "Return sends",
                                s.send_shortcut,
                                SendShortcut::ReturnSends,
                                |s, v| s.send_shortcut = v,
                            ))
                            .child(self.settings_option(
                                "settings-send-CmdReturn".into(),
                                "Cmd+Return sends",
                                s.send_shortcut,
                                SendShortcut::CmdReturnSends,
                                |s, v| s.send_shortcut = v,
                            )),
                    ),
            )
            .child(self.h_divider())
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .flex_wrap()
                    .center_y()
                    .child(
                        row()
                            .key("Reset to defaults")
                            .role("button")
                            .label("Reset to defaults")
                            .min_h(44.0)
                            .px(14.0)
                            .center()
                            .radius(8.0)
                            .border(1.0, Color::srgb(self.divider))
                            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                            .focusable(true)
                            .tab_always(true)
                            .press_on_return()
                            .hover(Color::srgb(self.ink).alpha(0.06))
                            .on_press(|s: &mut State| s.reset_settings())
                            .child(self.name_text("Reset to defaults", self.ink)),
                    )
                    .child(
                        self.meta_text(s.settings_status.unwrap_or(""), self.teal)
                            .key("settings-status")
                            .live_region(LiveRegion::Polite),
                    ),
            );
        col()
            .key("settings")
            .grow(1.0)
            .shrink()
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_settings)
            .child(header)
            .child(body)
    }

    pub(super) fn viewer_view(self, s: &State, attachment: &DemoAttachment, dark: bool) -> El {
        let sel = self.selection_fill();
        let mut meta_parts = vec![
            attachment.mime_type.clone(),
            format_bytes(attachment.size as u64),
        ];
        if let Some((w, h)) = attachment.dimensions {
            meta_parts.push(format!("{w}×{h}"));
        }
        let mut header_row = row().w_full().px(16.0).py(10.0).gap(8.0).center_y().child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(
                    text(attachment.file_name.clone())
                        .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                        .color(Color::srgb(self.ink))
                        .key("viewer-title")
                        .selectable(true)
                        .selection_color(sel),
                )
                .child(
                    self.small_meta_text(meta_parts.join(" · "), self.muted)
                        .key("viewer-meta")
                        .selectable(true)
                        .selection_color(sel),
                ),
        );
        if let Some(preview) = &attachment.text_preview {
            let copy_text = preview.clone();
            if s.viewer_copied {
                header_row = header_row.child(
                    self.small_meta_text("Copied", self.teal)
                        .key("viewer-copied-status")
                        .live_region(LiveRegion::Polite),
                );
            }
            header_row = header_row.child(self.icon_button(
                "Copy attachment text",
                "Copy text",
                IconKind::Copy,
                true,
                false,
                false,
                move |s, tx| {
                    tx.copy(copy_text.clone());
                    s.viewer_copied = true;
                },
            ));
        }
        header_row = header_row.child(self.icon_button(
            "Close viewer",
            "Close viewer",
            IconKind::Close,
            true,
            true,
            false,
            State::close_viewer,
        ));
        let header = col()
            .key("viewer-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(header_row)
            .child(self.h_divider());
        let content = if let Some(preview) = &attachment.text_preview {
            col()
                .key("viewer-text")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .selection_group(true)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(16.0)
                .child(
                    self.mono_text(preview, self.ink)
                        .w_full()
                        .wrap()
                        .selectable(true)
                        .selection_color(sel),
                )
        } else if attachment.mime_type == "image/png" {
            col()
                .key("viewer-image")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(24.0)
                .gap(12.0)
                .center()
                .child(
                    row()
                        .radius(10.0)
                        .border(1.0, Color::srgb(self.divider))
                        .child(
                            row()
                                .size(320.0, 180.0)
                                .pixels(&procedural_wireframe_pixels(dark))
                                .label("Demo wireframe preview"),
                        ),
                )
                .child(
                    self.name_text(attachment.file_name.clone(), self.ink)
                        .selectable(true)
                        .selection_color(sel),
                )
                .child(
                    self.meta_text(meta_parts.join(" · "), self.muted)
                        .selectable(true)
                        .selection_color(sel),
                )
        } else {
            col()
                .key("viewer-binary")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(24.0)
                .gap(8.0)
                .center()
                .child(self.name_text(attachment.file_name.clone(), self.ink))
                .child(self.meta_text(meta_parts.join(" · "), self.muted))
                .child(self.meta_text(
                    "Binary file preview not available for this demo attachment.",
                    self.muted,
                ))
        };
        col()
            .key("attachment-viewer")
            .grow(1.0)
            .shrink()
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_viewer)
            .child(header)
            .child(content)
    }

    pub(super) fn info_panel(self, s: &State, chat: usize, narrow: bool) -> El {
        let pinned = s.pinned.contains(&chat);
        let muted = s.muted.contains(&chat);
        let archived = s.archived.contains(&chat);
        let unread = s.message_count_unread(chat);
        let mut shared_files: Vec<(usize, DemoAttachment)> = Vec::new();
        if chat < CHAT_COUNT {
            for idx in [HISTORY - 3, HISTORY - 6, HISTORY - 10] {
                if let Some(att) = fixture_attachment(chat, idx) {
                    shared_files.push((idx, att));
                }
            }
        }
        if let Some(sent) = s.sent.get(&chat) {
            for (offset, msg) in sent.iter().enumerate() {
                if let Some(att) = &msg.attachment {
                    shared_files.push((HISTORY + offset, att.clone()));
                }
            }
        }
        let header = col()
            .key("info-header")
            .w_full()
            .fill(Color::srgb(self.paper))
            .child(
                row()
                    .w_full()
                    .px(16.0)
                    .py(10.0)
                    .gap(8.0)
                    .center_y()
                    .justify_between()
                    .child(
                        text("Chat Info")
                            .font(TextStyle::new(16.0 * self.scale, 650.0).lh(22.0 * self.scale))
                            .color(Color::srgb(self.ink)),
                    )
                    .child(self.icon_button(
                        "Close info",
                        "Close info",
                        IconKind::Close,
                        true,
                        true,
                        false,
                        State::close_info,
                    )),
            )
            .child(self.h_divider());
        let mut status_parts = Vec::new();
        if let Some(kind_label) = demo_chat_kind_label(chat) {
            status_parts.push(kind_label.to_owned());
        }
        if demo_is_community(chat) {
            status_parts.push(format!("{} topics", DEMO_TOPICS.len()));
        }
        if pinned {
            status_parts.push("Pinned".to_owned());
        }
        if muted {
            status_parts.push("Muted".to_owned());
        }
        if archived {
            status_parts.push("Archived".to_owned());
        }
        if unread > 0 {
            status_parts.push(format!("{unread} unread"));
        }
        let status_line = if status_parts.is_empty() {
            "Active local demo chat".to_owned()
        } else {
            status_parts.join(" · ")
        };
        let mut body = col()
            .key("info-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(16.0)
            .gap(12.0)
            .child(
                self.name_text(chat_title_for(s, chat), self.ink)
                    .selectable(true)
                    .selection_color(self.selection_fill()),
            )
            .child(self.meta_text(status_line, self.muted))
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .flex_wrap()
                    .child(self.icon_button(
                        "Info pin",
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
                        "Info mute",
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
                        "Info archive",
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
                        "Info find",
                        "Find",
                        IconKind::Search,
                        true,
                        false,
                        false,
                        |s, tx| {
                            s.info_open = false;
                            s.find_open = true;
                            tx.focus_when_shown("find-in-chat", true);
                        },
                    )),
            )
            .child(self.h_divider())
            .child(self.name_text("Shared files", self.ink));
        if shared_files.is_empty() {
            body = body.child(self.meta_text("No shared files yet.", self.muted));
        } else {
            for (idx, att) in shared_files {
                let view_key = format!("info-view-{idx}");
                let view_key_cb = view_key.clone();
                let att_cb = att.clone();
                body = body.child(
                    row()
                        .key(format!("shared-file-{idx}"))
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .justify_between()
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .gap(1.0)
                                .child(self.name_text(att.file_name, self.ink).truncate())
                                .child(self.small_meta_text(
                                    format!(
                                        "{} · {}",
                                        att.mime_type,
                                        format_bytes(att.size as u64)
                                    ),
                                    self.muted,
                                )),
                        )
                        .child(
                            self.icon_button(
                                "info-view",
                                "View attachment",
                                IconKind::View,
                                true,
                                false,
                                false,
                                move |s, tx| {
                                    s.open_viewer(att_cb.clone(), view_key_cb.clone(), tx);
                                },
                            )
                            .key(view_key),
                        ),
                );
            }
        }
        let panel = col()
            .key("info-panel")
            .h_full()
            .fill(Color::srgb(self.paper))
            .on_escape(State::close_info)
            .child(header)
            .child(body);
        if narrow {
            panel.grow(1.0).shrink()
        } else {
            panel.w(280.0).shrink()
        }
    }
}
