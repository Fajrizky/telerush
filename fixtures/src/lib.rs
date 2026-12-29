//! Deterministic, zero-based chat fixtures. No history is stored.

pub const CHAT_COUNT: usize = 1_000;
pub const MESSAGES_PER_CHAT: usize = 100_000;
pub const MAX_WINDOW: usize = 256;

const BODIES: [&str; 8] = [
    "OK",
    "Sampai jumpa besok 👋",
    "مرحبا بالعالم",
    "東京で会いましょう 🌸",
    "[photo] sunset.jpg",
    "[voice] 00:17",
    "שלום לכולם",
    "Please check the updated schedule before the meeting. We moved the afternoon session to the library and added a short break before the final discussion.",
];

/// Panics if `chat` is outside `0..CHAT_COUNT`.
pub fn chat_title(chat: usize) -> String {
    assert!(chat < CHAT_COUNT);
    format!("Chat {chat}")
}

/// Panics if either coordinate is outside the fixture.
pub fn message(chat: usize, index: usize) -> String {
    assert!(chat < CHAT_COUNT && index < MESSAGES_PER_CHAT);
    let body = BODIES[(3 * chat + index) % BODIES.len()];
    format!("{body} ({chat}:{index})")
}

/// Yields up to `MAX_WINDOW` consecutive messages, starting at `start`.
/// Invalid chats and starts beyond the last message yield an empty iterator.
pub fn window(chat: usize, start: usize, len: usize) -> impl ExactSizeIterator<Item = String> {
    let count = if chat < CHAT_COUNT {
        len.min(MAX_WINDOW)
            .min(MESSAGES_PER_CHAT.saturating_sub(start))
    } else {
        0
    };
    (0..count).map(move |offset| message(chat, start + offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_vectors() {
        assert_eq!(chat_title(0), "Chat 0");
        assert_eq!(chat_title(999), "Chat 999");
        assert_eq!(message(0, 0), "OK (0:0)");
        assert_eq!(message(0, 2), "مرحبا بالعالم (0:2)");
        assert_eq!(message(1, 0), "東京で会いましょう 🌸 (1:0)");
        assert_eq!(message(999, 99_999), "[photo] sunset.jpg (999:99999)");
    }

    #[test]
    fn windows_are_capped_and_clipped() {
        let mut page = window(4, 17, usize::MAX);
        assert_eq!(page.len(), 256);
        assert_eq!(page.next(), Some(message(4, 17)));
        assert_eq!(page.last(), Some(message(4, 272)));
        assert!(window(999, 99_998, 3).eq([message(999, 99_998), message(999, 99_999)]));
        assert_eq!(window(0, 0, 1).len(), 1);
    }

    #[test]
    fn empty_windows() {
        assert_eq!(window(0, 0, 0).count(), 0);
        assert_eq!(window(1_000, 0, 1).count(), 0);
        assert_eq!(window(0, 100_000, 1).count(), 0);
        assert_eq!(window(0, usize::MAX, usize::MAX).count(), 0);
    }

    #[test]
    #[should_panic]
    fn rejects_invalid_title() {
        chat_title(1_000);
    }

    #[test]
    #[should_panic]
    fn rejects_invalid_chat() {
        message(1_000, 0);
    }

    #[test]
    #[should_panic]
    fn rejects_invalid_index() {
        message(0, 100_000);
    }
}
