use rune::{Color, El, LineCap, Shape, canvas, row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Search,
    Send,
    Attach,
    Settings,
    NewChat,
    Pin,
    Pinned,
    Info,
    Mute,
    Unmute,
    Archive,
    Unarchive,
    Close,
    Back,
    Up,
    Down,
    Latest,
    Reply,
    Copy,
    Edit,
    Delete,
    Retry,
    Download,
    View,
    Sort,
    MarkAllRead,
    Activity,
    Chats,
    Unread,
    Brand,
}

pub fn build_shape(kind: IconKind, size: f32, color: Color) -> Shape {
    // `view_box(24.0, 24.0)` scales coordinates to element bounds while keeping stroke widths in points.
    let w = (1.65 * (size / 18.0)).clamp(1.35, 2.2);
    let cap = LineCap::Round;
    let base = Shape::new().view_box(24.0, 24.0);
    let stroke = |s: Shape, d: &str| s.stroke_svg(d, w, cap, color);
    let fill = |s: Shape, d: &str| s.fill_svg(d, color);

    match kind {
        IconKind::Search => stroke(
            base,
            "M11 4.5C7.41 4.5 4.5 7.41 4.5 11C4.5 14.59 7.41 17.5 11 17.5C14.59 17.5 17.5 14.59 17.5 11C17.5 7.41 14.59 4.5 11 4.5Z M15.8 15.8L20 20",
        ),
        IconKind::Send => stroke(
            base,
            "M20.5 3.5L10.5 13.5 M20.5 3.5L14 20.5L10.5 13.5L3.5 10L20.5 3.5Z",
        ),
        IconKind::Attach => stroke(
            base,
            "M16.5 7.5V16.25C16.5 18.87 14.37 21 11.75 21C9.13 21 7 18.87 7 16.25V7.25C7 5.18 8.68 3.5 10.75 3.5C12.82 3.5 14.5 5.18 14.5 7.25V15.5C14.5 16.6 13.6 17.5 12.5 17.5C11.4 17.5 10.5 16.6 10.5 15.5V8.5",
        ),
        IconKind::Settings => {
            let s = stroke(
                base,
                "M4 6.5H7.5 M12.5 6.5H20 M4 12H11.5 M16.5 12H20 M4 17.5H6 M11 17.5H20",
            );
            stroke(
                s,
                "M10 4.25C8.76 4.25 7.75 5.26 7.75 6.5C7.75 7.74 8.76 8.75 10 8.75C11.24 8.75 12.25 7.74 12.25 6.5C12.25 5.26 11.24 4.25 10 4.25Z M14 9.75C12.76 9.75 11.75 10.76 11.75 12C11.75 13.24 12.76 14.25 14 14.25C15.24 14.25 16.25 13.24 16.25 12C16.25 10.76 15.24 9.75 14 9.75Z M8.5 15.25C7.26 15.25 6.25 16.26 6.25 17.5C6.25 18.74 7.26 19.75 8.5 19.75C9.74 19.75 10.75 18.74 10.75 17.5C10.75 16.26 9.74 15.25 8.5 15.25Z",
            )
        }
        IconKind::NewChat => stroke(
            base,
            "M11.5 5H6.5C5.12 5 4 6.12 4 7.5V17.5C4 18.88 5.12 20 6.5 20H16.5C17.88 20 19 18.88 19 17.5V12.5 M18.2 3.8C18.98 3.02 20.22 3.02 21 3.8C21.78 4.58 21.78 5.82 21 6.6L12.5 15.1L9 16L9.9 12.5L18.2 3.8Z",
        ),
        IconKind::Pin => stroke(
            base,
            "M14.5 3.5L20.5 9.5L19 11L17.2 10.5L13.5 14.2L14 16.5L12.5 18L9.5 15L4.5 20L9 14.5L6 11.5L7.5 10L9.8 10.5L13.5 6.8L13 5L14.5 3.5Z",
        ),
        IconKind::Pinned => {
            let filled = fill(
                base,
                "M14.5 3.5L20.5 9.5L19 11L17.2 10.5L13.5 14.2L14 16.5L12.5 18L9.5 15L9 14.5L6 11.5L7.5 10L9.8 10.5L13.5 6.8L13 5L14.5 3.5Z",
            );
            stroke(filled, "M9.5 14.5L4.5 19.5")
        }
        IconKind::Info => {
            let ring = stroke(
                base,
                "M12 3.5C7.31 3.5 3.5 7.31 3.5 12C3.5 16.69 7.31 20.5 12 20.5C16.69 20.5 20.5 16.69 20.5 12C20.5 7.31 16.69 3.5 12 3.5Z M12 11.2V16.5",
            );
            fill(
                ring,
                "M12 6.8C11.34 6.8 10.8 7.34 10.8 8C10.8 8.66 11.34 9.2 12 9.2C12.66 9.2 13.2 8.66 13.2 8C13.2 7.34 12.66 6.8 12 6.8Z",
            )
        }
        IconKind::Unmute => stroke(
            base,
            "M18 10.2C18 6.89 15.31 4.2 12 4.2C8.69 4.2 6 6.89 6 10.2C6 14.8 4.2 16.4 4.2 16.4H19.8C19.8 16.4 18 14.8 18 10.2Z M10.1 19.2C10.52 20 11.21 20.5 12 20.5C12.79 20.5 13.48 20 13.9 19.2",
        ),
        IconKind::Mute => stroke(
            base,
            "M17.9 12.5C17.95 11.7 18 10.9 18 10.2C18 6.89 15.31 4.2 12 4.2C10.85 4.2 9.77 4.52 8.85 5.08 M6.4 8.2C6.14 8.82 6 9.5 6 10.2C6 14.8 4.2 16.4 4.2 16.4H15.2 M10.1 19.2C10.52 20 11.21 20.5 12 20.5C12.79 20.5 13.48 20 13.9 19.2 M4 4L20 20",
        ),
        IconKind::Archive => stroke(
            base,
            "M4.5 5H19.5C20.33 5 21 5.67 21 6.5V7.5C21 8.33 20.33 9 19.5 9H4.5C3.67 9 3 8.33 3 7.5V6.5C3 5.67 3.67 5 4.5 5Z M5 9V17.5C5 18.88 6.12 20 7.5 20H16.5C17.88 20 19 18.88 19 17.5V9 M9.5 13.2H14.5",
        ),
        IconKind::Unarchive => stroke(
            base,
            "M4.5 5H19.5C20.33 5 21 5.67 21 6.5V7.5C21 8.33 20.33 9 19.5 9H4.5C3.67 9 3 8.33 3 7.5V6.5C3 5.67 3.67 5 4.5 5Z M5 9V17.5C5 18.88 6.12 20 7.5 20H16.5C17.88 20 19 18.88 19 17.5V9 M12 16.8V11.8 M9.3 14.2L12 11.5L14.7 14.2",
        ),
        IconKind::Close => stroke(base, "M6 6L18 18 M18 6L6 18"),
        IconKind::Back => stroke(base, "M14.5 6L8.5 12L14.5 18"),
        IconKind::Up => stroke(base, "M6 14.5L12 8.5L18 14.5"),
        IconKind::Down => stroke(base, "M6 9.5L12 15.5L18 9.5"),
        IconKind::Latest => stroke(base, "M6 8.5L12 14.5L18 8.5 M6 18.5H18"),
        IconKind::Reply => stroke(
            base,
            "M9.5 7.5L4.5 12L9.5 16.5 M4.5 12H13C16.87 12 19.5 14.3 19.5 18",
        ),
        IconKind::Copy => stroke(
            base,
            "M10.5 8.5H17.5C18.6 8.5 19.5 9.4 19.5 10.5V17.5C19.5 18.6 18.6 19.5 17.5 19.5H10.5C9.4 19.5 8.5 18.6 8.5 17.5V10.5C8.5 9.4 9.4 8.5 10.5 8.5Z M6 15.5H5.5C4.67 15.5 4 14.83 4 14V6C4 4.9 4.9 4 6 4H14C14.83 4 15.5 4.67 15.5 5.5V6",
        ),
        IconKind::Edit => stroke(
            base,
            "M16.5 4.5C17.4 3.6 18.85 3.6 19.75 4.5C20.65 5.4 20.65 6.85 19.75 7.75L9.2 18.3L4.5 19.5L5.7 14.8L16.5 4.5Z M14.2 6.8L17.2 9.8",
        ),
        IconKind::Delete => stroke(
            base,
            "M4 6.5H20 M9.2 6.5V4.8C9.2 4.08 9.78 3.5 10.5 3.5H13.5C14.22 3.5 14.8 4.08 14.8 4.8V6.5 M6.3 6.5L7.1 18.2C7.2 19.35 8.15 20.25 9.3 20.25H14.7C15.85 20.25 16.8 19.35 16.9 18.2L17.7 6.5 M10.2 10.8V16.2 M13.8 10.8V16.2",
        ),
        IconKind::Retry => stroke(
            base,
            "M19.2 12C19.2 15.98 15.98 19.2 12 19.2C8.02 19.2 4.8 15.98 4.8 12C4.8 8.02 8.02 4.8 12 4.8C14.3 4.8 16.35 5.88 17.67 7.56 M18.2 4.1V8H14.3",
        ),
        IconKind::Download => stroke(
            base,
            "M12 4.2V14.8 M7.5 10.8L12 15.3L16.5 10.8 M4.5 16.5V18C4.5 19.1 5.4 20 6.5 20H17.5C18.6 20 19.5 19.1 19.5 18V16.5",
        ),
        IconKind::View => {
            let eye = stroke(
                base,
                "M2.5 12C4.7 7.6 8.1 5.5 12 5.5C15.9 5.5 19.3 7.6 21.5 12C19.3 16.4 15.9 18.5 12 18.5C8.1 18.5 4.7 16.4 2.5 12Z",
            );
            stroke(
                eye,
                "M12 9.1C10.4 9.1 9.1 10.4 9.1 12C9.1 13.6 10.4 14.9 12 14.9C13.6 14.9 14.9 13.6 14.9 12C14.9 10.4 13.6 9.1 12 9.1Z",
            )
        }
        IconKind::Sort => stroke(base, "M8 6V18 M5 9L8 6L11 9 M16 18V6 M13 15L16 18L19 15"),
        IconKind::MarkAllRead => stroke(
            base,
            "M2.8 12.6L6.6 16.4L14 8.2 M9.4 16.4L11.2 18.2L20.8 8.2",
        ),
        IconKind::Activity => stroke(base, "M2.5 12H6.5L9.5 5.5L14.5 18.5L17.5 12H21.5"),
        IconKind::Chats => stroke(
            base,
            "M6.5 5H17.5C19.16 5 20.5 6.34 20.5 8V14C20.5 15.66 19.16 17 17.5 17H9.5L4.5 20.5V8C4.5 6.34 5.84 5 6.5 5Z",
        ),
        IconKind::Unread => {
            let bubble = stroke(
                base,
                "M12.5 5H6.5C4.84 5 3.5 6.34 3.5 8V20.5L8.5 17H16.5C18.16 17 19.5 15.66 19.5 14V11.5",
            );
            fill(
                bubble,
                "M18 3.5C16.34 3.5 15 4.84 15 6.5C15 8.16 16.34 9.5 18 9.5C19.66 9.5 21 8.16 21 6.5C21 4.84 19.66 3.5 18 3.5Z",
            )
        }
        IconKind::Brand => {
            let blade = fill(base, "M3 11.2 L21 3.8 L19 7.4 L3 13.9 Z");
            fill(
                blade,
                "M7.8 12.8 L17.6 8.8 L15.6 12.4 L11 14.2 L11 20.2 L7.8 21.5 Z",
            )
        }
    }
}

pub fn build_brand_mark_shape() -> Shape {
    Shape::new()
        .view_box(24.0, 24.0)
        .fill_svg("M3 11.2 L21 3.8 L19 7.4 L3 13.9 Z", Color::srgb(0x71decb))
        .fill_svg(
            "M7.8 12.8 L17.6 8.8 L15.6 12.4 L11 14.2 L11 20.2 L7.8 21.5 Z",
            Color::srgb(0xf1f5f4),
        )
}

pub fn render_brand_mark(size: f32) -> El {
    let inner = size * 0.68;
    let radius = (size * 0.22).round();
    row()
        .size(size, size)
        .center()
        .radius(radius)
        .fill(Color::srgb(0x151b1b))
        .border(1.0, Color::srgb(0x71decb).alpha(0.24))
        .child(canvas(build_brand_mark_shape()).size(inner, inner))
}

pub fn render(kind: IconKind, size: f32, color: Color) -> El {
    canvas(build_shape(kind, size, color)).size(size, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_kind_builds_non_empty_shape() {
        let all = [
            IconKind::Search,
            IconKind::Send,
            IconKind::Attach,
            IconKind::Settings,
            IconKind::NewChat,
            IconKind::Pin,
            IconKind::Pinned,
            IconKind::Info,
            IconKind::Mute,
            IconKind::Unmute,
            IconKind::Archive,
            IconKind::Unarchive,
            IconKind::Close,
            IconKind::Back,
            IconKind::Up,
            IconKind::Down,
            IconKind::Latest,
            IconKind::Reply,
            IconKind::Copy,
            IconKind::Edit,
            IconKind::Delete,
            IconKind::Retry,
            IconKind::Download,
            IconKind::View,
            IconKind::Sort,
            IconKind::MarkAllRead,
            IconKind::Activity,
            IconKind::Chats,
            IconKind::Unread,
            IconKind::Brand,
        ];
        for kind in all {
            let shape = build_shape(kind, 18.0, Color::WHITE);
            assert!(!shape.is_empty(), "{kind:?}");
        }
        assert!(!build_brand_mark_shape().is_empty());
    }
}
