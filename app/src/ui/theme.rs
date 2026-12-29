use rune::{Color, El, TextStyle, text};

/// Base surface/accent palette shared by the demo and live inbox views.
pub fn palette(dark: bool) -> (u32, u32, u32, u32, u32, u32, u32) {
    if dark {
        (
            0x151b1b, 0xf1f5f4, 0xb1bfbd, 0x71decb, 0x202827, 0x183d38, 0x2d3836,
        )
    } else {
        (
            0xffffff, 0x192322, 0x505d5c, 0x00695f, 0xf3f6f5, 0xd8efeb, 0xd6dfdd,
        )
    }
}

pub fn label(value: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(Color::srgb(color))
}
