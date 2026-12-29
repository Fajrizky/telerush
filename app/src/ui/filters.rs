#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Folder {
    #[default]
    All,
    Unread,
    Pinned,
    Drafts,
    Muted,
    Archived,
}

impl Folder {
    pub fn title(self) -> &'static str {
        match self {
            Self::All => "Chats",
            Self::Unread => "Unread",
            Self::Pinned => "Pinned",
            Self::Drafts => "Drafts",
            Self::Muted => "Muted",
            Self::Archived => "Archived",
        }
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::All),
            1 => Some(Self::Unread),
            2 => Some(Self::Pinned),
            3 => Some(Self::Drafts),
            4 => Some(Self::Muted),
            5 => Some(Self::Archived),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortOrder {
    #[default]
    Recent,
    UnreadFirst,
    NameAsc,
}

impl SortOrder {
    pub fn next(self) -> Self {
        match self {
            Self::Recent => Self::UnreadFirst,
            Self::UnreadFirst => Self::NameAsc,
            Self::NameAsc => Self::Recent,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::UnreadFirst => "Unread",
            Self::NameAsc => "A-Z",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_from_index_and_titles() {
        assert_eq!(Folder::from_index(0), Some(Folder::All));
        assert_eq!(Folder::from_index(1), Some(Folder::Unread));
        assert_eq!(Folder::from_index(2), Some(Folder::Pinned));
        assert_eq!(Folder::from_index(3), Some(Folder::Drafts));
        assert_eq!(Folder::from_index(4), Some(Folder::Muted));
        assert_eq!(Folder::from_index(5), Some(Folder::Archived));
        assert_eq!(Folder::from_index(6), None);
        assert_eq!(Folder::All.title(), "Chats");
        assert_eq!(Folder::Archived.title(), "Archived");
    }

    #[test]
    fn sort_order_cycles_and_labels() {
        assert_eq!(SortOrder::Recent.next(), SortOrder::UnreadFirst);
        assert_eq!(SortOrder::UnreadFirst.next(), SortOrder::NameAsc);
        assert_eq!(SortOrder::NameAsc.next(), SortOrder::Recent);
        assert_eq!(SortOrder::Recent.label(), "Recent");
        assert_eq!(SortOrder::UnreadFirst.label(), "Unread");
        assert_eq!(SortOrder::NameAsc.label(), "A-Z");
    }
}
