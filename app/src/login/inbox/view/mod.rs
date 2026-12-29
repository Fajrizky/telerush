mod composer;
mod overlays;
mod sidebar;
mod timeline;

use super::super::*;
use super::state::Inbox;
use crate::ui::theme::palette;
use rune::LiveRegion;
use telerush_rune::icons::{self, IconKind};

#[derive(Clone, Copy)]
pub(super) struct Style {
    pub(super) paper: u32,
    pub(super) ink: u32,
    pub(super) muted: u32,
    pub(super) teal: u32,
    pub(super) side: u32,
    pub(super) selected: u32,
    pub(super) divider: u32,
    pub(super) scale: f32,
}

impl Style {
    pub(super) fn selection_fill(self) -> Color {
        Color::srgb(self.teal).alpha(0.28)
    }

    pub(super) fn hline(self) -> El {
        el().w_full().h(1.0).fill(Color::srgb(self.divider))
    }

    pub(super) fn vline(self) -> El {
        el().w(1.0).h_full().fill(Color::srgb(self.divider))
    }

    pub(super) fn copy(self, value: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
        let lh = match size as i32 {
            11 => 15.0,
            12 => 16.0,
            15 => 21.0,
            14 => 19.0,
            13 => 18.0,
            16 => 22.0,
            18 => 24.0,
            _ => (size * 1.38).round(),
        };
        text(value.into())
            .font(TextStyle::new(size * self.scale, weight).lh(lh * self.scale))
            .color(Color::srgb(color))
    }

    pub(super) fn hint(self, value: impl Into<String>) -> El {
        self.copy(value, 13.0, 400.0, self.muted).w_full().wrap()
    }

    pub(super) fn button(
        self,
        name: &'static str,
        enabled: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        self.button_with_key(name, name, enabled, action)
    }

    pub(super) fn button_with_key(
        self,
        key: &'static str,
        name: &'static str,
        enabled: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        let send = enabled && name.starts_with("Send");
        let fg = if send {
            self.paper
        } else if enabled {
            self.ink
        } else {
            self.muted
        };
        let fill = if send {
            Color::srgb(self.teal)
        } else if enabled {
            Color::TRANSPARENT
        } else {
            Color::srgb(self.side).alpha(0.5)
        };
        let control = row()
            .key(key)
            .role("button")
            .label(name)
            .min_h(44.0)
            .min_w(44.0)
            .px(10.0)
            .center()
            .radius(8.0)
            .fill(fill)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(self.copy(name, 14.0, 600.0, fg));
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control
                .border(1.0, Color::srgb(self.divider))
                .disabled(true)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn icon_button(
        self,
        key: impl Into<String>,
        label: &'static str,
        kind: IconKind,
        primary: bool,
        active: bool,
        enabled: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        let (bg, fg) = match (enabled, primary, active) {
            (false, _, _) => (Color::srgb(self.side).alpha(0.5), self.muted),
            (true, true, _) => (Color::srgb(self.teal), self.paper),
            (true, false, true) => (Color::srgb(self.selected), self.teal),
            (true, false, false) => (Color::TRANSPARENT, self.ink),
        };
        let icon_size = 18.0 * self.scale.min(1.3);
        let control = row()
            .key(key.into())
            .role("button")
            .label(label)
            .min_h(44.0)
            .min_w(44.0)
            .center()
            .radius(8.0)
            .fill(bg)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(kind, icon_size, Color::srgb(fg)));
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control
                .border(1.0, Color::srgb(self.divider))
                .disabled(true)
        }
    }

    pub(super) fn icon_text_button(
        self,
        key: impl Into<String>,
        label: &'static str,
        text_label: &'static str,
        kind: IconKind,
        active: bool,
        action: impl Fn(&mut Login, &mut Tx) + 'static,
    ) -> El {
        let fg = if active { self.teal } else { self.ink };
        let bg = if active {
            Color::srgb(self.selected)
        } else {
            Color::TRANSPARENT
        };
        let icon_size = 16.0 * self.scale.min(1.3);
        row()
            .key(key.into())
            .role("button")
            .label(label)
            .min_h(44.0)
            .min_w(44.0)
            .px(10.0)
            .gap(6.0)
            .center()
            .radius(8.0)
            .fill(bg)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(fg).alpha(0.08))
            .on_press(action)
            .child(icons::render(kind, icon_size, Color::srgb(fg)))
            .child(self.copy(text_label, 13.0, 600.0, fg))
    }
}

impl Inbox {
    pub(in crate::login) fn view(&self, cx: &mut Cx<Login>, settings: AppConfig) -> El {
        let dark = settings.appearance.is_dark(cx.system_dark());
        let (paper, ink, muted, teal, side, selected, divider) = palette(dark);
        let style = Style {
            paper,
            ink,
            muted,
            teal,
            side,
            selected,
            divider,
            scale: cx.system_text_scale() * settings.text_scale.factor(),
        };
        let narrow = cx.window_size().0 < 720.0;
        self.narrow.set(narrow);
        let mut root = col()
            .key("live")
            .w_full()
            .h_full()
            .fill(Color::srgb(paper))
            .on_window_focus(|s: &mut Login, focused, tx| {
                if focused && let Some(chat) = s.inbox().and_then(|i| i.selected) {
                    s.read_visible(chat, tx);
                }
            });
        if let Some(message) = self.snapshot.notice {
            root = root.child(
                style
                    .hint(message)
                    .key("notice")
                    .px(16.0)
                    .py(6.0)
                    .live_region(LiveRegion::Polite),
            );
        }
        let mut content = row().key("panes").w_full().grow(1.0).min_h(0.0);
        let show_sidebar =
            !narrow || (!self.settings_open && !self.diagnostics_open && self.selected.is_none());
        let show_main =
            !narrow || self.settings_open || self.diagnostics_open || self.selected.is_some();
        let win_w = cx.window_size().0;
        let rail_w = if narrow { 52.0 } else { 56.0 };
        let list_w = settings.sidebar_width.width().min(win_w * 0.42);
        let sidebar_total_w = rail_w + 1.0 + list_w;
        if show_sidebar {
            content = content.child(style.sidebar(self, narrow, list_w, settings));
        }
        if !narrow {
            content = content.child(style.vline());
        }
        let show_drawer = self.info_open && win_w >= 960.0;
        let show_info_full = self.info_open && win_w < 960.0;
        if show_main {
            if self.diagnostics_open {
                let diag_w = win_w - if narrow { 0.0 } else { sidebar_total_w + 1.0 };
                content = content.child(style.diagnostics_view(self, settings, diag_w));
            } else if self.settings_open {
                content = content.child(style.settings_view(self, settings));
            } else if show_info_full
                && let Some(id) = self.selected
                && let Some(c) = self.active(id)
            {
                content = content.child(style.info_panel(self, c, true));
            } else {
                content = content.child(style.conversation(
                    self,
                    narrow,
                    win_w
                        - if narrow {
                            0.0
                        } else {
                            sidebar_total_w + 1.0 + if show_drawer { 281.0 } else { 0.0 }
                        },
                    settings,
                ));
                if show_drawer
                    && let Some(id) = self.selected
                    && let Some(c) = self.active(id)
                {
                    content = content
                        .child(style.vline())
                        .child(style.info_panel(self, c, false));
                }
            }
        }
        root.child(content)
    }
}
