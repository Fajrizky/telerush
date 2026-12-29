mod overlays;
mod sidebar;
mod timeline;

use super::fixtures::*;
use super::state::*;
use crate::ui::theme::palette;
use rune::{Color, Cx, El, TextStyle, Tx, col, row, text};
use telerush_rune::icons::{self, IconKind};
use telerush_rune::settings::Appearance;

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
    pub(super) fn for_dark(dark: bool, scale: f32) -> Self {
        let (paper, ink, muted, teal, side, selected, divider) = palette(dark);
        Self {
            paper,
            ink,
            muted,
            teal,
            side,
            selected,
            divider,
            scale,
        }
    }

    pub(super) fn msg_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(TextStyle::new(15.0 * self.scale, 400.0).lh(21.0 * self.scale))
            .color(Color::srgb(color))
    }

    pub(super) fn name_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(TextStyle::new(14.0 * self.scale, 600.0).lh(19.0 * self.scale))
            .color(Color::srgb(color))
    }

    pub(super) fn meta_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(TextStyle::new(13.0 * self.scale, 400.0).lh(18.0 * self.scale))
            .color(Color::srgb(color))
    }

    pub(super) fn small_meta_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(
                TextStyle::new(12.0 * self.scale, 400.0)
                    .lh(16.0 * self.scale)
                    .features("tnum"),
            )
            .color(Color::srgb(color))
    }

    pub(super) fn mono_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(
                TextStyle::new(13.0 * self.scale, 400.0)
                    .lh(19.0 * self.scale)
                    .mono(),
            )
            .color(Color::srgb(color))
    }

    pub(super) fn tabular_meta_text(self, value: impl Into<String>, color: u32) -> El {
        text(value.into())
            .font(
                TextStyle::new(13.0 * self.scale, 400.0)
                    .lh(18.0 * self.scale)
                    .features("tnum"),
            )
            .color(Color::srgb(color))
    }

    pub(super) fn selection_fill(self) -> Color {
        Color::srgb(self.teal).alpha(0.28)
    }

    pub(super) fn h_divider(self) -> El {
        row().w_full().h(1.0).fill(Color::srgb(self.divider))
    }

    pub(super) fn v_divider(self) -> El {
        col().w(1.0).h_full().fill(Color::srgb(self.divider))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn icon_button(
        self,
        key: &'static str,
        accessible_label: &'static str,
        kind: IconKind,
        enabled: bool,
        primary: bool,
        active: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let fg = if primary && enabled {
            self.paper
        } else if !enabled {
            self.muted
        } else if active {
            self.teal
        } else {
            self.ink
        };
        let fill = if primary && enabled {
            Color::srgb(self.teal)
        } else if active && enabled {
            Color::srgb(self.selected)
        } else {
            Color::TRANSPARENT
        };
        let icon_size = 18.0 * self.scale.min(1.3);
        let mut control = row()
            .key(key)
            .role("button")
            .label(accessible_label)
            .min_h(44.0)
            .min_w(44.0)
            .center()
            .radius(8.0)
            .fill(fill)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(icons::render(kind, icon_size, Color::srgb(fg)));
        if !primary && !enabled {
            control = control.border(1.0, Color::srgb(self.divider));
        }
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control.disabled(true)
        }
    }

    pub(super) fn button(
        self,
        name: &'static str,
        enabled: bool,
        primary: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let fg = if primary && enabled {
            self.paper
        } else if enabled {
            self.ink
        } else {
            self.muted
        };
        let fill = if primary && enabled {
            Color::srgb(self.teal)
        } else {
            Color::TRANSPARENT
        };
        let mut control = row()
            .key(name)
            .role("button")
            .label(name)
            .min_h(44.0)
            .min_w(44.0)
            .px(10.0)
            .center()
            .radius(8.0)
            .fill(fill)
            .focus_ring(2.0, 2.0, Color::srgb(self.teal))
            .child(self.name_text(name, fg));
        if !primary && !enabled {
            control = control.border(1.0, Color::TRANSPARENT);
        }
        if enabled {
            control
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover(Color::srgb(fg).alpha(0.08))
                .on_press(action)
        } else {
            control.disabled(true)
        }
    }

    pub(super) fn appearance_option(self, current: Appearance, choice: Appearance) -> El {
        let chosen = current == choice;
        let name = choice.name();
        let fg = if chosen { self.teal } else { self.ink };
        let mut option = row()
            .key(format!("appearance-{name}"))
            .role("button")
            .label(format!("Appearance: {name}"))
            .a11y_selected(chosen)
            .w_full()
            .min_h(44.0)
            .px(12.0)
            .center_y()
            .justify_between()
            .radius(8.0)
            .fill(Color::srgb(if chosen { self.selected } else { self.side }))
            .focus_ring(2.0, -2.0, Color::srgb(self.teal))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .hover(Color::srgb(self.ink).alpha(0.06))
            .on_press(move |s: &mut State, tx: &mut Tx| s.set_appearance(choice, tx))
            .child(self.name_text(name, fg));
        if chosen {
            option = option.child(self.name_text("✓", self.teal).key("appearance-check"));
        }
        option
    }
}

pub(super) fn view(s: &State, cx: &mut Cx<State>) -> El {
    let style = Style::for_dark(cx.system_dark(), cx.system_text_scale());
    let root = row()
        .key("demo")
        .w_full()
        .h_full()
        .fill(Color::srgb(style.paper));
    if s.empty {
        return root;
    }
    let dark = s.appearance.is_dark(cx.system_dark());
    let style = Style::for_dark(dark, cx.system_text_scale() * s.text_size.factor());
    let root = row()
        .key("demo")
        .w_full()
        .h_full()
        .fill(Color::srgb(style.paper));
    let width = cx.window_size().0;
    let narrow = width < NARROW_BREAKPOINT;
    s.last_narrow.set(narrow);
    let mut panes = root;
    if let Some(att) = &s.viewer {
        if !narrow {
            panes = panes
                .child(style.sidebar(s, narrow, width))
                .child(style.v_divider());
        }
        return panes.child(style.viewer_view(s, att, dark));
    }
    if s.diagnostics_open {
        let pane_width = if narrow {
            width
        } else {
            panes = panes
                .child(style.sidebar(s, narrow, width))
                .child(style.v_divider());
            width - sidebar_total_width(s, width) - 1.0
        };
        return panes.child(style.diagnostics_view(s, pane_width));
    }
    if s.settings_open {
        if !narrow {
            panes = panes
                .child(style.sidebar(s, narrow, width))
                .child(style.v_divider());
        }
        return panes.child(style.settings_view(s));
    }
    if s.info_open
        && let Some(chat) = s.selected
    {
        if width < INFO_DRAWER_BREAKPOINT {
            if !narrow {
                panes = panes
                    .child(style.sidebar(s, narrow, width))
                    .child(style.v_divider());
            }
            return panes.child(style.info_panel(s, chat, true));
        }
        let conv_width = width - sidebar_total_width(s, width) - 282.0;
        return panes
            .child(style.sidebar(s, false, width))
            .child(style.v_divider())
            .child(style.conversation(s, false, conv_width))
            .child(style.v_divider())
            .child(style.info_panel(s, chat, false));
    }
    if !narrow || s.selected.is_none() {
        panes = panes.child(style.sidebar(s, narrow, width));
        if !narrow {
            panes = panes.child(style.v_divider());
        }
    }
    if !narrow || s.selected.is_some() {
        let conv_width = width
            - if narrow {
                0.0
            } else {
                sidebar_total_width(s, width) + 1.0
            };
        panes = panes.child(style.conversation(s, narrow, conv_width));
    }
    panes
}

// Default to login when launched directly (including macOS LaunchServices -psn_*).
// Keep probes, benchmark flags and Rune inspection tools out of the login process.
