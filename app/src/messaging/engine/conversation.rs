use super::super::{Chat, ChatKind, Message, media};
use super::td_parse::{
    kind, list, message_forum_topic_id, number, parse_entities, parse_reactions, parse_rich_media,
    preview, string, text,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

#[derive(Default, Clone, Copy)]
pub(super) struct SupergroupMeta {
    pub(super) is_channel: bool,
    pub(super) is_forum: bool,
    pub(super) member_count: u32,
}

#[derive(Default)]
pub(super) struct Conversation {
    pub(super) row: Chat,
    pub(super) order: i64,
    pub(super) archive_order: i64,
    pub(super) last_id: i64,
    pub(super) last_read_outbox_id: i64,
    pub(super) supergroup_id: i64,
    pub(super) basic_group_id: i64,
    pub(super) private_user_id: i64,
    pub(super) protected: bool,
    pub(super) muted: Option<bool>,
    pub(super) typing_since: Option<Instant>,
}

impl Conversation {
    pub(super) fn is_muted(
        &self,
        muted_private: bool,
        muted_groups: bool,
        muted_channels: bool,
    ) -> bool {
        self.muted.unwrap_or(match self.row.kind {
            ChatKind::Private => muted_private,
            ChatKind::Channel => muted_channels,
            ChatKind::Group | ChatKind::Forum => muted_groups,
        })
    }
    pub(super) fn permissions(&mut self, p: &Value) {
        self.row.can_send = p["can_send_basic_messages"] == true;
        self.row.can_photo = p["can_send_photos"] == true;
        self.row.can_document = p["can_send_documents"] == true;
        self.row.can_create_topics = p["can_create_topics"] == true;
    }

    pub(super) fn settings(&mut self, s: &Value) {
        self.muted = (s["use_default_mute_for"] == false).then(|| number(&s["mute_for"]) > 0);
    }

    pub(super) fn positions(&mut self, v: &Value) {
        let positions = list(&v["positions"]);
        if let Some(pos) = positions
            .iter()
            .find(|p| kind(&p["list"]) == "chatListMain")
        {
            self.order = number(&pos["order"]);
            self.row.pinned = pos["is_pinned"] == true;
        } else if !positions.is_empty() {
            self.order = 0;
            self.row.pinned = false;
        }
        if let Some(pos) = positions
            .iter()
            .find(|p| kind(&p["list"]) == "chatListArchive")
        {
            self.archive_order = number(&pos["order"]);
        } else if !positions.is_empty() {
            self.archive_order = 0;
        }
        self.row.archived = self.archive_order > 0 && self.order == 0;
    }

    pub(super) fn draft(&mut self, draft_msg: &Value) {
        let draft_txt = string(&draft_msg["input_message_text"]["text"]["text"]).trim();
        self.row.server_draft = (!draft_txt.is_empty()).then(|| Arc::from(draft_txt));
    }

    pub(super) fn last(&mut self, message: &Value) {
        self.last_id = number(&message["id"]);
        if self.last_id == 0 {
            self.row.preview = Arc::default();
            self.row.last_date = 0;
            self.row.last_outgoing = false;
            self.row.last_read = false;
        } else {
            self.row.preview = preview(&message["content"]);
            self.row.last_date = number(&message["date"]);
            self.row.last_outgoing = message["is_outgoing"] == true;
            self.row.last_read = self.row.last_outgoing && self.last_id <= self.last_read_outbox_id;
        }
    }
}

pub(super) struct Entry {
    pub(super) row: Message,
    pub(super) user: i64,
    pub(super) sender_chat: i64,
    pub(super) reply_to_id: i64,
    pub(super) savable: bool,
}

impl Entry {
    pub(super) fn new(v: &Value) -> Self {
        let state = kind(&v["sending_state"]);
        let retry_after = number(&v["sending_state"]["retry_after"]);
        let reply_to_id = match number(&v["reply_to"]["message_id"]) {
            0 => number(&v["reply_to_message_id"]),
            id => id,
        };
        let savable = v["can_be_saved"] == true
            && v["self_destruct_type"].is_null()
            && v["ephemeral_content"].is_null()
            && v["is_secret"] != true
            && v["has_protected_content"] != true
            && v["self_destruct_in"].as_f64().unwrap_or_default() == 0.0;
        let raw_topic_id = message_forum_topic_id(v);
        Self {
            row: Message {
                id: number(&v["id"]),
                topic_id: (raw_topic_id != 0).then_some(raw_topic_id),
                date: number(&v["date"]),
                edited: number(&v["edit_date"]) > 0,
                outgoing: v["is_outgoing"] == true,
                pending: state == "messageSendingStatePending",
                failed: state == "messageSendingStateFailed",
                retry_allowed: state == "messageSendingStateFailed"
                    && v["sending_state"]["can_retry"] == true
                    && retry_after <= 0,
                text: text(&v["content"]).into(),
                entities: parse_entities(&v["content"]),
                reactions: parse_reactions(&v["interaction_info"]),
                rich_media: parse_rich_media(&v["content"]),
                attachment: savable.then(|| media::attachment(v)).flatten(),
                ..Default::default()
            },
            user: number(&v["sender_id"]["user_id"]),
            sender_chat: number(&v["sender_id"]["chat_id"]),
            reply_to_id,
            savable,
        }
    }

    pub(super) fn edit(&mut self, content: &Value) {
        self.row.text = text(content).into();
        self.row.entities = parse_entities(content);
        self.row.rich_media = parse_rich_media(content);
        self.row.attachment = if self.savable {
            media::attachment(&json!({"@type":"message", "can_be_saved":true, "content":content}))
        } else {
            None
        };
    }
}

pub(super) struct History {
    pub(super) tag: String,
    pub(super) before: i64,
    pub(super) jump: Option<i64>,
    // A history response can predate a deletion or edit on the update stream.
    pub(super) changes: HashMap<i64, Option<Value>>,
}
