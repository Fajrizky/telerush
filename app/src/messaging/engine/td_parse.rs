use super::super::{EntityKind, Reaction, RichMedia, TextEntity};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn kind(v: &Value) -> &str {
    v["@type"].as_str().unwrap_or_default()
}

pub(super) fn number(v: &Value) -> i64 {
    // TDLib serializes int64 (not int53) as decimal strings.
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .unwrap_or_default()
}

pub(super) fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub(super) fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(super) fn message_forum_topic_id(v: &Value) -> i64 {
    let topic = &v["topic_id"];
    if kind(topic) == "messageTopicForum" {
        let id = number(&topic["forum_topic_id"]);
        if id != 0 {
            return id;
        }
    }
    number(&v["message_thread_id"])
}

pub(super) fn forum_topic_param(topic_id: i64) -> Value {
    json!({
        "@type": "messageTopicForum",
        "forum_topic_id": topic_id
    })
}

pub(super) fn text(content: &Value) -> &str {
    if kind(content) == "messageText" {
        return string(&content["text"]["text"]);
    }
    let caption = string(&content["caption"]["text"]);
    if !caption.is_empty() {
        return caption;
    }
    match kind(content) {
        "messagePhoto" => "Photo",
        "messageDocument" => "Document",
        "messageVideo" => "Video",
        "messageVideoNote" => "Video message",
        "messageVoiceNote" => "Voice message",
        "messageAudio" => "Audio",
        "messageSticker" => "Sticker",
        "messageAnimation" => "Animation",
        "messagePoll" => "Poll",
        "messageCall" => "Call",
        "messageLocation" => "Location",
        "messageContact" => "Contact",
        "messageForumTopicCreated" => "Topic created",
        "messageForumTopicEdited" => "Topic edited",
        "messageForumTopicIsClosedToggled" => {
            if content["is_closed"] == true {
                "Topic closed"
            } else {
                "Topic reopened"
            }
        }
        "messageForumTopicIsHiddenToggled" => {
            if content["is_hidden"] == true {
                "General topic hidden"
            } else {
                "General topic shown"
            }
        }
        _ => "Unsupported message",
    }
}

pub(super) fn preview(content: &Value) -> Arc<str> {
    text(content).chars().take(120).collect::<String>().into()
}

pub(super) fn parse_user_status(status: &Value) -> (Arc<str>, bool) {
    match kind(status) {
        "userStatusOnline" => ("Online".into(), true),
        "userStatusRecently" => ("Last seen recently".into(), false),
        "userStatusLastWeek" => ("Last seen within a week".into(), false),
        "userStatusLastMonth" => ("Last seen within a month".into(), false),
        "userStatusOffline" => {
            if number(&status["was_online"]) > 0 {
                ("Last seen offline".into(), false)
            } else {
                ("Offline".into(), false)
            }
        }
        _ => (Arc::default(), false),
    }
}

pub(super) fn parse_rich_media(content: &Value) -> Option<RichMedia> {
    match kind(content) {
        "messagePoll" => {
            let poll = &content["poll"];
            let question = string(&poll["question"]["text"]);
            let question = if question.is_empty() {
                string(&poll["question"])
            } else {
                question
            };
            let raw_opts = list(&poll["options"]);
            let mut chosen_options = Vec::new();
            let options = raw_opts
                .iter()
                .enumerate()
                .map(|(idx, o)| {
                    if o["is_chosen"] == true {
                        chosen_options.push(idx);
                    }
                    let txt = string(&o["text"]["text"]);
                    let txt = if txt.is_empty() {
                        string(&o["text"])
                    } else {
                        txt
                    };
                    let votes = number(&o["voter_count"]).max(0) as u32;
                    let pct = number(&o["vote_percentage"]).clamp(0, 100) as u8;
                    (txt.into(), votes, pct)
                })
                .collect();
            let allows_multiple = poll["type"]["allow_multiple_answers"] == true;
            Some(RichMedia::Poll {
                question: question.into(),
                options,
                chosen_options,
                allows_multiple,
                total_voters: number(&poll["total_voter_count"]).max(0) as u32,
                is_closed: poll["is_closed"] == true,
            })
        }
        "messageVoiceNote" => Some(RichMedia::Voice {
            duration_secs: number(&content["voice_note"]["duration"]).max(0) as u32,
        }),
        "messageVideo" => Some(RichMedia::Video {
            duration_secs: number(&content["video"]["duration"]).max(0) as u32,
            is_note: false,
        }),
        "messageVideoNote" => Some(RichMedia::Video {
            duration_secs: number(&content["video_note"]["duration"]).max(0) as u32,
            is_note: true,
        }),
        "messageSticker" => Some(RichMedia::Sticker {
            emoji: string(&content["sticker"]["emoji"]).into(),
        }),
        _ => None,
    }
}

pub(super) fn utf16_to_utf8_offset(s: &str, u16_pos: usize) -> Option<usize> {
    let mut u16_acc = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_acc == u16_pos {
            return Some(byte_idx);
        }
        u16_acc += ch.len_utf16();
        if u16_acc > u16_pos {
            return None;
        }
    }
    (u16_acc == u16_pos).then_some(s.len())
}

pub(super) fn formatted_text_value(content: &Value) -> &Value {
    match kind(content) {
        "messageText" => &content["text"],
        _ => &content["caption"],
    }
}

pub(super) fn parse_entities(content: &Value) -> Vec<TextEntity> {
    let formatted = formatted_text_value(content);
    let body = string(&formatted["text"]);
    if body.is_empty() {
        return Vec::new();
    }
    list(&formatted["entities"])
        .iter()
        .filter_map(|e| {
            let off = usize::try_from(number(&e["offset"])).ok()?;
            let len = usize::try_from(number(&e["length"])).ok()?;
            if len == 0 {
                return None;
            }
            let start = utf16_to_utf8_offset(body, off)?;
            let end = utf16_to_utf8_offset(body, off.checked_add(len)?)?;
            if end <= start {
                return None;
            }
            let ty = &e["type"];
            let kind = match kind(ty) {
                "textEntityTypeBold" => EntityKind::Bold,
                "textEntityTypeItalic" => EntityKind::Italic,
                "textEntityTypeCode" => EntityKind::Code,
                "textEntityTypePre" | "textEntityTypePreCode" => EntityKind::Pre,
                "textEntityTypeSpoiler" => EntityKind::Spoiler,
                "textEntityTypeUrl" => EntityKind::Url,
                "textEntityTypeTextUrl" => {
                    let url = string(&ty["url"]);
                    if url.is_empty() {
                        return None;
                    }
                    EntityKind::TextUrl(url.into())
                }
                "textEntityTypeMention" => EntityKind::Mention,
                _ => return None,
            };
            Some(TextEntity {
                offset: start,
                length: end - start,
                kind,
            })
        })
        .collect()
}

pub(crate) fn build_formatted_text(input: &str) -> Value {
    let mut out = String::with_capacity(input.len());
    let mut entities: Vec<Value> = Vec::new();
    let mut rest = input;
    let mut u16_pos = 0usize;

    let push_entity = |entities: &mut Vec<Value>, ty: &str, offset: usize, len: usize| {
        if len > 0 {
            entities.push(json!({
                "@type":"textEntity",
                "offset":offset,
                "length":len,
                "type":{"@type":ty}
            }));
        }
    };

    while !rest.is_empty() {
        let matched = if let Some(after) = rest.strip_prefix("```") {
            after.find("```").map(|end| {
                let inner = &after[..end];
                ("textEntityTypePre", inner, &after[end + 3..])
            })
        } else if let Some(after) = rest.strip_prefix("**") {
            after
                .find("**")
                .filter(|&end| end > 0)
                .map(|end| ("textEntityTypeBold", &after[..end], &after[end + 2..]))
        } else if let Some(after) = rest.strip_prefix('`') {
            after
                .find('`')
                .filter(|&end| end > 0)
                .map(|end| ("textEntityTypeCode", &after[..end], &after[end + 1..]))
        } else if let Some(after) = rest.strip_prefix('*') {
            after
                .find('*')
                .filter(|&end| end > 0)
                .map(|end| ("textEntityTypeItalic", &after[..end], &after[end + 1..]))
        } else {
            None
        };
        if let Some((ty, inner, next_rest)) = matched {
            let len_u16: usize = inner.chars().map(char::len_utf16).sum();
            out.push_str(inner);
            push_entity(&mut entities, ty, u16_pos, len_u16);
            u16_pos += len_u16;
            rest = next_rest;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            u16_pos += ch.len_utf16();
            rest = &rest[ch.len_utf8()..];
        }
    }

    json!({
        "@type":"formattedText",
        "text":out,
        "entities":entities
    })
}

pub(super) fn parse_reactions(interaction_info: &Value) -> Vec<Reaction> {
    list(&interaction_info["reactions"]["reactions"])
        .iter()
        .filter_map(|r| {
            if kind(&r["type"]) != "reactionTypeEmoji" {
                return None;
            }
            let emoji = string(&r["type"]["emoji"]);
            let count = number(&r["total_count"]).max(0) as u32;
            if emoji.is_empty() || count == 0 {
                return None;
            }
            Some(Reaction {
                emoji: emoji.into(),
                count,
                chosen: r["is_chosen"] == true,
            })
        })
        .collect()
}
