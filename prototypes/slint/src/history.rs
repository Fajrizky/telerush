use std::collections::HashMap;
use telerush_fixtures::{window, CHAT_COUNT, MAX_WINDOW, MESSAGES_PER_CHAT};

pub const PAGE: usize = MAX_WINDOW;

#[derive(Default)]
pub struct History {
    pub chat: usize,
    pub back: usize,
    local: HashMap<usize, Vec<String>>,
}

impl History {
    pub fn open(&mut self, chat: usize) {
        assert!(chat < CHAT_COUNT);
        self.chat = chat;
        self.back = 0;
    }

    fn sent(&self) -> &[String] {
        self.local.get(&self.chat).map_or(&[], Vec::as_slice)
    }

    pub fn total(&self) -> usize {
        MESSAGES_PER_CHAT + self.sent().len()
    }

    pub fn start(&self) -> usize {
        (self.total() - self.back).saturating_sub(PAGE)
    }

    pub fn older(&mut self) {
        if self.start() > 0 {
            self.back += PAGE;
        }
    }

    pub fn newer(&mut self) {
        self.back = self.back.saturating_sub(PAGE);
    }

    pub fn append(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.local.entry(self.chat).or_default().push(text.into());
        self.back = 0;
        true
    }

    pub fn rows(&self) -> impl Iterator<Item = (String, bool)> + '_ {
        let start = self.start();
        let end = self.total() - self.back;
        let local = start.saturating_sub(MESSAGES_PER_CHAT)..end.saturating_sub(MESSAGES_PER_CHAT);
        window(self.chat, start, end - start)
            .map(|text| (text, false))
            .chain(self.sent()[local].iter().cloned().map(|text| (text, true)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_to_first_and_back_without_gaps() {
        let mut h = History::default();
        h.open(CHAT_COUNT - 1);
        assert_eq!(h.rows().last().unwrap().0, "[photo] sunset.jpg (999:99999)");
        let mut end = MESSAGES_PER_CHAT;
        loop {
            let len = h.rows().count();
            assert!((1..=MAX_WINDOW).contains(&len));
            assert_eq!(h.start() + len, end);
            end = h.start();
            h.older();
            if end == 0 {
                break;
            }
        }
        assert_eq!(h.start(), 0);
        while h.back != 0 {
            h.newer();
        }
        h.newer();
        assert_eq!(h.start(), MESSAGES_PER_CHAT - PAGE);
    }

    #[test]
    fn local_rows_cross_pages_and_stay_in_their_chat() {
        let mut h = History::default();
        h.older();
        assert!(!h.append("  \n"));
        assert_eq!(h.back, PAGE);
        for i in 0..=PAGE {
            assert!(h.append(&format!("  local {i} ")));
        }
        assert_eq!(h.rows().count(), PAGE);
        assert_eq!(h.rows().next(), Some(("local 1".into(), true)));
        h.older();
        assert_eq!(h.rows().last(), Some(("local 0".into(), true)));
        h.open(1);
        assert_eq!(h.total(), MESSAGES_PER_CHAT);
        h.open(0);
        assert_eq!(h.rows().last(), Some((format!("local {PAGE}"), true)));
    }
}
