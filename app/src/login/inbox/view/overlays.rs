use super::super::super::*;
use super::super::platform::{FileChoice, open_external_url, reveal_in_finder};
use super::super::state::{AttachmentView, Inbox, attachment_summary, plain_name};
use crate::ui::format::{MIB, format_bytes};
use rune::{LiveRegion, Pixels, SurfaceFit};
use telerush_rune::diagnostics::{self, format_bytes_short};
use telerush_rune::icons::IconKind;
use telerush_rune::messaging::{Chat, ChatKind, Preview, Request, Transfer, is_safe_download_path};

use super::Style;

impl Style {
    pub(super) fn diagnostics_view(self, inbox: &Inbox, settings: AppConfig, width: f32) -> El {
        let diag = &inbox.diagnostics;
        let sys = diag.sys();
        let latest = diag.latest();
        let cpu_values: Vec<f32> = diag.samples().iter().map(|s| s.cpu_pct).collect();
        let has_footprint = latest.and_then(|s| s.footprint_bytes).is_some();
        let mem_values: Vec<f32> = diag
            .samples()
            .iter()
            .filter_map(|s| {
                if has_footprint {
                    s.footprint_bytes.map(|b| b as f32 / (1024.0 * 1024.0))
                } else {
                    Some(s.rss_kib as f32 / 1024.0)
                }
            })
            .collect();
        let cpu_text = latest
            .map(|s| format!("{:.1}%", s.cpu_pct))
            .unwrap_or_else(|| "n/a".to_owned());
        let rss_bytes = latest.map(|s| s.rss_kib.saturating_mul(1024));
        let rss_text = rss_bytes
            .map(format_bytes_short)
            .unwrap_or_else(|| "n/a".to_owned());
        let peak_rss_text = if diag.peak_rss_kib() > 0 {
            format_bytes_short(diag.peak_rss_kib().saturating_mul(1024))
        } else {
            "n/a".to_owned()
        };
        let footprint_text = latest
            .and_then(|s| s.footprint_bytes)
            .map(format_bytes_short)
            .unwrap_or_else(|| "Unavailable".to_owned());
        let peak_footprint_text = diag
            .peak_footprint_bytes()
            .map(format_bytes_short)
            .unwrap_or_else(|| "Unavailable".to_owned());
        let total_ram_text = sys
            .total_ram_bytes
            .map(format_bytes_short)
            .unwrap_or_else(|| "n/a".to_owned());
        let mem_card_title = if has_footprint {
            "Memory (footprint)"
        } else {
            "Memory (RSS)"
        };
        let mem_card_value = if has_footprint {
            format!("{footprint_text} / {total_ram_text}")
        } else {
            format!("{rss_text} / {total_ram_text}")
        };
        let mem_card_subtitle = if has_footprint {
            format!("Peak {peak_footprint_text} · RSS {rss_text}")
        } else {
            format!("Footprint unavailable · Peak RSS {peak_rss_text}")
        };
        let header = row()
            .key("diagnostics-header")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(2.0)
                    .child(
                        self.copy("Resources & Diagnostics", 18.0, 650.0, self.ink)
                            .key("diagnostics-title"),
                    )
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(self.copy(diag.uptime_text(), 12.0, 400.0, self.muted))
                            .child(
                                self.copy(
                                    if inbox.diagnostics_paused {
                                        "Paused"
                                    } else {
                                        "Live (2s)"
                                    },
                                    12.0,
                                    600.0,
                                    if inbox.diagnostics_paused {
                                        self.muted
                                    } else {
                                        self.teal
                                    },
                                )
                                .key("diag-live-badge"),
                            ),
                    ),
            )
            .child(
                self.button_with_key(
                    "Toggle diagnostics live",
                    if inbox.diagnostics_paused {
                        "Resume"
                    } else {
                        "Pause"
                    },
                    true,
                    |s, _| s.toggle_diagnostics_live(),
                )
                .label(if inbox.diagnostics_paused {
                    "Resume live updates"
                } else {
                    "Pause live updates"
                }),
            )
            .child(self.icon_button(
                "Refresh diagnostics",
                "Refresh diagnostics",
                IconKind::Retry,
                false,
                false,
                true,
                |s, _| s.refresh_diagnostics(),
            ))
            .child(self.icon_button(
                "Close diagnostics",
                "Close diagnostics",
                IconKind::Close,
                false,
                false,
                true,
                Login::close_diagnostics,
            ));
        let stroke = Color::srgb(self.teal);
        let fill = Color::srgb(self.teal).alpha(0.18);
        let cpu_card = col()
            .key("diag-cpu-card")
            .grow(1.0)
            .shrink()
            .padding(12.0)
            .gap(6.0)
            .radius(10.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(self.copy("CPU", 13.0, 600.0, self.muted))
            .child(
                self.copy(cpu_text.clone(), 20.0, 650.0, self.ink)
                    .key("diag-cpu-value"),
            )
            .child(self.copy(
                format!("{} cores · PID {}", sys.cores, diag.pid()),
                12.0,
                400.0,
                self.muted,
            ))
            .child(diagnostics::sparkline(
                &cpu_values,
                25.0,
                stroke,
                fill,
                48.0,
            ));
        let mem_card = col()
            .key("diag-mem-card")
            .grow(1.0)
            .shrink()
            .padding(12.0)
            .gap(6.0)
            .radius(10.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(self.copy(mem_card_title, 13.0, 600.0, self.muted))
            .child(
                self.copy(mem_card_value, 20.0, 650.0, self.ink)
                    .key("diag-mem-value"),
            )
            .child(self.copy(mem_card_subtitle, 12.0, 400.0, self.muted))
            .child(diagnostics::sparkline(
                &mem_values,
                64.0,
                stroke,
                fill,
                48.0,
            ));
        let cards = if width >= 560.0 {
            row().w_full().gap(12.0).child(cpu_card).child(mem_card)
        } else {
            col().w_full().gap(12.0).child(cpu_card).child(mem_card)
        };
        let mut body = col()
            .key("diagnostics-body")
            .w_full()
            .max_w(720.0)
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .child(cards);
        if let Some(status) = inbox.diagnostics_status {
            body = body.child(
                self.copy(status, 12.0, 400.0, self.muted)
                    .key("diag-status")
                    .live_region(LiveRegion::Polite),
            );
        }
        if let (Some(used), Some(total)) = (sys.disk_used_bytes, sys.disk_total_bytes) {
            let free = total.saturating_sub(used);
            let ratio = if total > 0 {
                used as f32 / total as f32
            } else {
                0.0
            };
            body = body.child(
                col()
                    .key("diag-disk-card")
                    .w_full()
                    .padding(12.0)
                    .gap(6.0)
                    .radius(10.0)
                    .fill(Color::srgb(self.side))
                    .border(1.0, Color::srgb(self.divider))
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .child(
                                self.copy(
                                    format!("Disk {} free", format_bytes_short(free)),
                                    13.0,
                                    600.0,
                                    self.ink,
                                )
                                .grow(1.0),
                            )
                            .child(self.copy(
                                format!(
                                    "{} / {}",
                                    format_bytes_short(used),
                                    format_bytes_short(total)
                                ),
                                12.0,
                                400.0,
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
        let kv_row = |label: &'static str, value: String| {
            col()
                .w_full()
                .child(
                    row()
                        .w_full()
                        .px(12.0)
                        .py(8.0)
                        .center_y()
                        .child(self.copy(label, 13.0, 400.0, self.muted).grow(1.0))
                        .child(self.copy(value, 13.0, 600.0, self.ink)),
                )
                .child(self.hline())
        };
        let (unread, pinned, drafts, muted) = inbox.folder_counts();
        let table = col()
            .key("diag-table")
            .w_full()
            .radius(10.0)
            .fill(Color::srgb(self.side))
            .border(1.0, Color::srgb(self.divider))
            .child(kv_row("Process", "TeleRush Rune (Live)".to_owned()))
            .child(kv_row("CPU", cpu_text))
            .child(kv_row("Physical footprint", footprint_text))
            .child(kv_row("Peak footprint", peak_footprint_text))
            .child(kv_row(
                "Resident (RSS)",
                format!("{rss_text} (peak {peak_rss_text})"),
            ))
            .child(kv_row("Physical memory", total_ram_text))
            .child(kv_row("Samples", diag.sample_count().to_string()))
            .child(kv_row(
                "Chats loaded",
                inbox.snapshot.chats.len().to_string(),
            ))
            .child(kv_row(
                "Messages in view",
                inbox.snapshot.messages.len().to_string(),
            ))
            .child(kv_row(
                "Unread / Pinned / Drafts / Muted",
                format!("{unread} / {pinned} / {drafts} / {muted}"),
            ))
            .child(
                row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .center_y()
                    .child(
                        self.copy("Active config", 13.0, 400.0, self.muted)
                            .grow(1.0),
                    )
                    .child(self.copy(
                        format!(
                            "{} · {} · {} · {}",
                            settings.appearance.name(),
                            settings.text_scale.name(),
                            settings.density.name(),
                            settings.sidebar_width.name()
                        ),
                        13.0,
                        600.0,
                        self.ink,
                    )),
            );
        body = body.child(table);
        col()
            .key("diagnostics-pane")
            .grow(1.0)
            .shrink()
            .h_full()
            .on_escape(Login::close_diagnostics)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
    }

    pub(super) fn settings_view(self, inbox: &Inbox, settings: AppConfig) -> El {
        let on = inbox.snapshot.notifications;
        let option = |key: &'static str,
                      label: &'static str,
                      selected: bool,
                      action: fn(&mut Login, &mut Tx)| {
            let fg = if selected { self.teal } else { self.ink };
            let bg = if selected {
                Color::srgb(self.selected)
            } else {
                Color::TRANSPARENT
            };
            let mut item = row()
                .key(key)
                .role("button")
                .label(label)
                .a11y_selected(selected)
                .min_h(44.0)
                .min_w(44.0)
                .px(12.0)
                .gap(6.0)
                .center_y()
                .radius(8.0)
                .fill(bg)
                .border(
                    1.0,
                    Color::srgb(if selected { self.teal } else { self.divider }),
                )
                .focus_ring(2.0, 2.0, Color::srgb(self.teal))
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
                .child(self.copy(label, 14.0, 600.0, fg));
            if selected {
                item = item.child(self.copy("✓", 14.0, 600.0, self.teal));
            }
            item
        };
        let section = |title: &'static str, controls: El| {
            col()
                .w_full()
                .gap(4.0)
                .child(self.copy(title, 14.0, 600.0, self.ink))
                .child(controls)
        };
        let header = row()
            .key("settings-header")
            .w_full()
            .px(16.0)
            .py(6.0)
            .gap(8.0)
            .center_y()
            .child(
                self.copy("Settings", 18.0, 650.0, self.ink)
                    .key("settings-title")
                    .grow(1.0),
            )
            .child(self.icon_button(
                "Done",
                "Done",
                IconKind::Close,
                false,
                false,
                true,
                Login::close_settings,
            ));
        let mut body = col()
            .key("settings-body")
            .w_full()
            .max_w(600.0)
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .child(section(
                "Appearance",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-appearance-system",
                        "System",
                        settings.appearance == Appearance::System,
                        |s, _| s.update_config(|c| c.appearance = Appearance::System),
                    ))
                    .child(option(
                        "set-appearance-light",
                        "Light",
                        settings.appearance == Appearance::Light,
                        |s, _| s.update_config(|c| c.appearance = Appearance::Light),
                    ))
                    .child(option(
                        "set-appearance-dark",
                        "Dark",
                        settings.appearance == Appearance::Dark,
                        |s, _| s.update_config(|c| c.appearance = Appearance::Dark),
                    )),
            ))
            .child(section(
                "Text size",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-scale-small",
                        "Small",
                        settings.text_scale == TextScale::Small,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::Small),
                    ))
                    .child(option(
                        "set-scale-default",
                        "Default",
                        settings.text_scale == TextScale::Default,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::Default),
                    ))
                    .child(option(
                        "set-scale-large",
                        "Large",
                        settings.text_scale == TextScale::Large,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::Large),
                    ))
                    .child(option(
                        "set-scale-xl",
                        "Extra Large",
                        settings.text_scale == TextScale::ExtraLarge,
                        |s, _| s.update_config(|c| c.text_scale = TextScale::ExtraLarge),
                    )),
            ))
            .child(section(
                "Message density",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-density-comfortable",
                        "Comfortable",
                        settings.density == Density::Comfortable,
                        |s, _| s.update_config(|c| c.density = Density::Comfortable),
                    ))
                    .child(option(
                        "set-density-compact",
                        "Compact",
                        settings.density == Density::Compact,
                        |s, _| s.update_config(|c| c.density = Density::Compact),
                    )),
            ))
            .child(section(
                "Send shortcut",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-send-return",
                        "Return sends",
                        settings.send_shortcut == SendShortcut::ReturnSends,
                        |s, _| s.update_config(|c| c.send_shortcut = SendShortcut::ReturnSends),
                    ))
                    .child(option(
                        "set-send-cmd-return",
                        "Cmd+Return sends",
                        settings.send_shortcut == SendShortcut::CmdReturnSends,
                        |s, _| s.update_config(|c| c.send_shortcut = SendShortcut::CmdReturnSends),
                    )),
            ))
            .child(section(
                "Sidebar width",
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(option(
                        "set-sidebar-compact",
                        "Compact",
                        settings.sidebar_width == SidebarWidth::Compact,
                        |s, _| s.update_config(|c| c.sidebar_width = SidebarWidth::Compact),
                    ))
                    .child(option(
                        "set-sidebar-standard",
                        "Standard",
                        settings.sidebar_width == SidebarWidth::Standard,
                        |s, _| s.update_config(|c| c.sidebar_width = SidebarWidth::Standard),
                    ))
                    .child(option(
                        "set-sidebar-wide",
                        "Wide",
                        settings.sidebar_width == SidebarWidth::Wide,
                        |s, _| s.update_config(|c| c.sidebar_width = SidebarWidth::Wide),
                    )),
            ))
            .child(section(
                "Notifications",
                row().child(self.button_with_key(
                    "Settings notifications",
                    if on {
                        "Notifications: on"
                    } else {
                        "Notifications: off"
                    },
                    true,
                    move |s, _| s.request(Request::Notifications(!on)),
                )),
            ))
            .child(
                col().w_full().gap(8.0).child(self.hline()).child(
                    row()
                        .gap(8.0)
                        .flex_wrap()
                        .center_y()
                        .child(self.button_with_key(
                            "Reset settings",
                            "Reset to defaults",
                            true,
                            |s, _| {
                                s.reset_settings();
                                if let Step::Ready(i) = &mut s.step {
                                    i.settings_notice = Some("Settings reset to defaults.");
                                }
                            },
                        )),
                ),
            );
        if let Some(notice) = inbox.settings_notice {
            body = body.child(
                self.hint(notice)
                    .key("settings-notice")
                    .live_region(LiveRegion::Polite),
            );
        }
        col()
            .key("settings-pane")
            .grow(1.0)
            .shrink()
            .h_full()
            .on_escape(Login::close_settings)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
    }

    #[allow(clippy::too_many_arguments)]

    pub(super) fn confirm(self, c: &Chat, f: &FileChoice) -> El {
        let id = c.id;
        let filename = plain_name(&f.path.file_name().unwrap_or_default().to_string_lossy());
        col()
            .key("confirm")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_escape(Login::cancel_file)
            .padding(16.0)
            .gap(12.0)
            .child(self.copy("Send attachment?", 18.0, 600.0, self.ink))
            .child(
                self.copy(
                    format!("To: {}", plain_name(&c.title)),
                    15.0,
                    600.0,
                    self.ink,
                )
                .w_full()
                .wrap_anywhere()
                .shrink(),
            )
            .child(
                self.copy(format!("File: {filename}"), 15.0, 400.0, self.ink)
                    .w_full()
                    .wrap_anywhere()
                    .shrink(),
            )
            .child(self.hint(format!(
                "{}. Photos: JPEG or PNG up to 10 MiB. Documents: up to 20 MiB.",
                format_bytes(f.bytes)
            )))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .flex_wrap()
                    .child(self.button("Cancel", true, Login::cancel_file))
                    .child(
                        self.button("Send photo", f.photo && c.can_photo, move |s, tx| {
                            s.attach(id, true, tx)
                        }),
                    )
                    .child(self.button("Send document", c.can_document, move |s, tx| {
                        s.attach(id, false, tx)
                    })),
            )
    }

    pub(super) fn attachment_viewer(self, v: &AttachmentView, viewer_copied: bool) -> El {
        let title = v
            .file_name
            .as_deref()
            .map(plain_name)
            .unwrap_or_else(|| plain_name(&v.label));
        let mut meta_parts = vec![plain_name(&v.label)];
        if let Some(mime) = &v.mime_type {
            meta_parts.push(plain_name(mime));
        }
        meta_parts.push(format_bytes(v.size));
        if let Some((w, h)) = v.dimensions {
            meta_parts.push(format!("{w}×{h}"));
        }
        let mut header = row()
            .key("viewer-header")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .child(
                self.copy(title, 16.0, 650.0, self.ink)
                    .key("viewer-title")
                    .grow(1.0)
                    .shrink()
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .max_lines(2),
            );
        if let Preview::Text { content, .. } = &v.preview {
            let text_to_copy = content.clone();
            if viewer_copied {
                header = header.child(
                    self.copy("Copied", 13.0, 400.0, self.muted)
                        .key("viewer-copied")
                        .live_region(LiveRegion::Polite),
                );
            }
            header = header.child(self.icon_button(
                "Copy attachment text",
                "Copy text",
                IconKind::Copy,
                false,
                false,
                true,
                move |s, tx| {
                    tx.copy(text_to_copy.clone());
                    if let Step::Ready(i) = &mut s.step {
                        i.viewer_copied = true;
                    }
                },
            ));
        }
        header = header.child(self.icon_button(
            "Close viewer",
            "Close",
            IconKind::Close,
            false,
            false,
            true,
            Login::close_viewer,
        ));
        let mut body = col()
            .key("viewer-body")
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .selection_group(true)
            .child(
                self.copy(meta_parts.join(" · "), 13.0, 400.0, self.muted)
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap(),
            );
        match &v.preview {
            Preview::Text { content, truncated } => {
                body = body.child(
                    col()
                        .w_full()
                        .padding(12.0)
                        .radius(8.0)
                        .fill(Color::srgb(self.side))
                        .border(1.0, Color::srgb(self.divider))
                        .child(
                            text(content.clone())
                                .font(
                                    TextStyle::new(13.0 * self.scale, 400.0)
                                        .family(rune::Family::Named("ui-monospace"))
                                        .lh(18.0 * self.scale),
                                )
                                .color(Color::srgb(self.ink))
                                .selectable(true)
                                .selection_color(self.selection_fill())
                                .wrap()
                                .key("viewer-text"),
                        ),
                );
                if *truncated {
                    body = body.child(self.hint("Preview truncated to first 16 KiB."));
                }
            }
            Preview::Image {
                width,
                height,
                rgba,
            } => {
                let px = Pixels::from_rgba(*width, *height, rgba.clone());
                let max_w = 560.0 * self.scale;
                let max_h = 420.0 * self.scale;
                let ratio = (max_w / (*width).max(1) as f32)
                    .min(max_h / (*height).max(1) as f32)
                    .min(1.0);
                let disp_w = ((*width as f32) * ratio).max(48.0);
                let disp_h = ((*height as f32) * ratio).max(48.0);
                body = body.child(
                    row()
                        .key("viewer-image")
                        .radius(10.0)
                        .border(1.0, Color::srgb(self.divider))
                        .fill(Color::srgb(self.side))
                        .child(
                            row()
                                .size(disp_w, disp_h)
                                .pixels_fit(&px, SurfaceFit::Fit)
                                .label("Attachment image preview"),
                        ),
                );
            }
            Preview::Binary => {
                body = body.child(
                    self.hint(
                        "Binary file preview not available. Use Reveal in Finder to inspect.",
                    )
                    .key("viewer-binary"),
                );
            }
            Preview::Unreadable => {
                body = body.child(
                    self.hint("Couldn’t read this saved file.")
                        .key("viewer-unreadable"),
                );
            }
        }
        if let Some(saved_path) = v.saved_path.clone()
            && is_safe_download_path(&saved_path)
        {
            body = body.child(
                row().child(
                    self.button("Reveal in Finder", true, move |_, _| {
                        let _ = reveal_in_finder(&saved_path);
                    })
                    .key("viewer-reveal"),
                ),
            );
        }
        col()
            .key("attachment-viewer")
            .grow(1.0)
            .shrink()
            .h_full()
            .on_escape(Login::close_viewer)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
    }

    pub(super) fn info_panel(self, i: &Inbox, c: &Chat, narrow: bool) -> El {
        let id = c.id;
        let is_pinned = i.pinned.contains(&id);
        let header = row()
            .key("info-header")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .child(
                self.copy("Chat Info", 16.0, 650.0, self.ink)
                    .key("info-title")
                    .grow(1.0),
            )
            .child(self.icon_button(
                "Close info",
                "Close",
                IconKind::Close,
                false,
                false,
                true,
                Login::close_info,
            ));
        let mut status_parts = vec![Some(c.kind.label())];
        let member_label = (c.member_count > 0).then(|| {
            if c.kind == ChatKind::Channel {
                format!("{} subscribers", c.member_count)
            } else {
                format!("{} members", c.member_count)
            }
        });
        if let Some(m) = member_label.as_deref() {
            status_parts.push(Some(m));
        }
        let topic_label = c
            .is_forum
            .then(|| format!("{} topics", i.snapshot.topics.len()));
        if let Some(t) = topic_label.as_deref() {
            status_parts.push(Some(t));
        }
        status_parts.extend([
            if c.muted { Some("Muted") } else { None },
            if c.unread > 0 {
                Some("Unread messages")
            } else {
                None
            },
            if c.can_send {
                Some("Can send")
            } else {
                Some("Read-only")
            },
        ]);
        let status_line: String = status_parts
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let mut info_actions = row()
            .gap(8.0)
            .flex_wrap()
            .child(self.button_with_key(
                "Info pin",
                if is_pinned { "Unpin" } else { "Pin" },
                true,
                move |s, _| {
                    if let Step::Ready(i) = &mut s.step
                        && !i.pinned.remove(&id)
                    {
                        i.pinned.insert(id);
                    }
                },
            ))
            .child(self.button_with_key("Info find", "Find", true, |s, tx| {
                if let Step::Ready(i) = &mut s.step {
                    i.info_open = false;
                    i.find_open = true;
                    tx.focus_when_shown("find-in-chat", true);
                }
            }));
        if matches!(
            c.kind,
            ChatKind::Group | ChatKind::Forum | ChatKind::Channel
        ) {
            if i.confirm_leave == Some(id) {
                info_actions = info_actions
                    .child(self.button_with_key(
                        "confirm-leave-btn",
                        "Confirm leave",
                        true,
                        move |s, tx| {
                            if let Step::Ready(i) = &mut s.step {
                                i.confirm_leave = None;
                                i.info_open = false;
                            }
                            s.select(None, tx);
                            s.request(Request::LeaveChat(id));
                        },
                    ))
                    .child(
                        self.button_with_key("cancel-leave-btn", "Cancel", true, |s, _| {
                            if let Step::Ready(i) = &mut s.step {
                                i.confirm_leave = None;
                            }
                        }),
                    );
            } else {
                info_actions = info_actions.child(self.button_with_key(
                    "leave-chat-btn",
                    "Leave chat",
                    true,
                    move |s, _| {
                        if let Step::Ready(i) = &mut s.step {
                            i.confirm_leave = Some(id);
                        }
                    },
                ));
            }
        }
        let mut body = col()
            .key("info-body")
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .child(
                self.copy(plain_name(&c.title), 16.0, 650.0, self.ink)
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap(),
            )
            .child(self.copy(status_line, 13.0, 400.0, self.muted).wrap())
            .child(info_actions)
            .child(self.hline())
            .child(self.copy("Shared files", 14.0, 600.0, self.ink));
        let mut shared_count = 0usize;
        for m in &i.snapshot.messages {
            if let Some(file) = &m.attachment {
                shared_count += 1;
                let msg_id = m.id;
                let action = match file.status {
                    Transfer::Saved => self.icon_button(
                        format!("info-view-{id}-{msg_id}"),
                        "View",
                        IconKind::View,
                        false,
                        false,
                        true,
                        move |s, tx| s.open_viewer(id, msg_id, tx),
                    ),
                    Transfer::Available if file.size <= 20 * MIB => self.icon_button(
                        format!("info-dl-{id}-{msg_id}"),
                        "Download",
                        IconKind::Download,
                        false,
                        false,
                        true,
                        move |s, _| {
                            if s.inbox().and_then(|i| i.active(id)).is_some() {
                                s.request(Request::Download {
                                    chat: id,
                                    message: msg_id,
                                });
                            }
                        },
                    ),
                    Transfer::Downloading => self.copy("Downloading…", 12.0, 400.0, self.muted),
                    _ => self.copy("Unavailable", 12.0, 400.0, self.muted),
                };
                body = body.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            self.copy(attachment_summary(file), 13.0, 400.0, self.ink)
                                .grow(1.0)
                                .shrink()
                                .wrap(),
                        )
                        .child(action),
                );
            }
        }
        if shared_count == 0 {
            body = body.child(self.hint("No shared files in loaded messages."));
        }
        let panel = col()
            .key("info-panel")
            .h_full()
            .fill(Color::srgb(self.side))
            .on_escape(Login::close_info)
            .child(header)
            .child(self.hline())
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            );
        if narrow {
            panel.grow(1.0).shrink()
        } else {
            panel.w(280.0)
        }
    }

    pub(super) fn url_confirm_view(self, url: &str) -> El {
        let confirmed = url.to_owned();
        col()
            .key("url-confirm")
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .on_escape(|s: &mut Login, _| s.close_url_confirm())
            .child(self.copy("Open external link?", 18.0, 650.0, self.ink))
            .child(
                self.copy(url.to_owned(), 14.0, 400.0, self.teal)
                    .key("url-confirm-value")
                    .w_full()
                    .selectable(true)
                    .selection_color(self.selection_fill())
                    .wrap_anywhere()
                    .shrink(),
            )
            .child(
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(self.button("Open", true, move |s, _| {
                        let _ = open_external_url(&confirmed);
                        s.close_url_confirm();
                    }))
                    .child(self.button("Cancel", true, |s, _| s.close_url_confirm())),
            )
    }
}
