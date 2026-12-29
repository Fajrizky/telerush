use std::collections::HashMap;
use telerush_fixtures::{MAX_WINDOW, MESSAGES_PER_CHAT, window};

#[derive(Default)]
pub struct History {
    pub chat: usize,
    pub draft: String,
    pub page: usize,
    sent: HashMap<usize, Vec<String>>,
}

impl History {
    pub fn open(&mut self, chat: usize) {
        if self.chat != chat {
            self.draft.clear();
            self.chat = chat;
        }
        self.page = 0;
    }

    pub fn send(&mut self) {
        if self.draft.trim().is_empty() {
            return;
        }
        self.sent
            .entry(self.chat)
            .or_default()
            .push(std::mem::take(&mut self.draft));
        self.page = 0;
    }

    pub fn total(&self) -> usize {
        MESSAGES_PER_CHAT + self.sent.get(&self.chat).map_or(0, Vec::len)
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        let end = self.total().saturating_sub(self.page * MAX_WINDOW);
        end.saturating_sub(MAX_WINDOW)..end
    }

    pub fn rows(&self) -> impl Iterator<Item = (bool, String)> + '_ {
        let range = self.range();
        let local = self.sent.get(&self.chat).map_or(&[][..], Vec::as_slice);
        let start = range.start.saturating_sub(MESSAGES_PER_CHAT);
        let end = range.end.saturating_sub(MESSAGES_PER_CHAT);
        window(self.chat, range.start, range.len())
            .map(|body| (false, body))
            .chain(local[start..end].iter().cloned().map(|body| (true, body)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_cover_history_once_including_local_overflow() {
        let mut history = History::default();
        history.open(999);
        for i in 0..=MAX_WINDOW {
            history.draft = i.to_string();
            history.send();
        }
        assert_eq!(history.rows().last(), Some((true, MAX_WINDOW.to_string())));
        let mut end = history.total();
        while end > 0 {
            let range = history.range();
            assert_eq!(range.end, end);
            assert!((1..=MAX_WINDOW).contains(&range.len()));
            assert_eq!(history.rows().count(), range.len());
            if history.page == 1 {
                assert_eq!(history.rows().last(), Some((true, "0".into())));
                assert_eq!(
                    history.rows().nth(MAX_WINDOW - 2),
                    Some((false, telerush_fixtures::message(999, 99_999)))
                );
            }
            end = range.start;
            history.page += 1;
        }
    }

    #[test]
    fn local_send_returns_to_latest_and_stays_in_its_chat() {
        let mut history = History::default();
        history.page = 2;
        history.draft = "  ".into();
        history.send();
        assert_eq!(history.total(), MESSAGES_PER_CHAT);
        history.draft = "Halo 👋".into();
        history.send();
        assert_eq!(history.page, 0);
        assert!(history.draft.is_empty());
        history.open(1);
        assert_eq!(history.total(), MESSAGES_PER_CHAT);
        history.open(0);
        assert_eq!(history.rows().last(), Some((true, "Halo 👋".into())));
    }
}
