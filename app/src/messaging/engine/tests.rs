use super::*;
use crate::messaging::Transfer;

fn chat(id: i64, order: i64) -> Value {
    json!({"@type":"updateNewChat","chat":{
        "id":id,"title":"Sample","type":{"@type":"chatTypePrivate","user_id":id},
        "permissions":{"can_send_basic_messages":true},
        "positions":[{"list":{"@type":"chatListMain"},"order":order.to_string()}]
    }})
}

fn message(chat: i64, id: i64) -> Value {
    json!({"@type":"message","chat_id":chat,"id":id,"is_outgoing":false,
        "sender_id":{"@type":"messageSenderUser","user_id":10},
        "content":{"@type":"messageText","text":{"text":"Sample"}}})
}

fn take(e: &mut Engine, ty: &str) -> Value {
    let requests = e.take_requests();
    assert!(
        requests
            .iter()
            .all(|v| string(&v["@extra"]).starts_with("msg:"))
    );
    requests.into_iter().find(|v| kind(v) == ty).unwrap()
}

fn opened() -> (Engine, Value) {
    let mut e = Engine::default();
    e.update(&chat(1, 20));
    e.start();
    e.request(Request::Open(1));
    let history = take(&mut e, "getChatHistory");
    (e, history)
}

fn page(e: &mut Engine, request: &Value, messages: Vec<Value>) {
    e.update(&json!({"@type":"messages","@extra":request["@extra"],"messages":messages}));
}

#[test]
fn early_chats_main_order_filters_and_pagination() {
    let mut e = Engine::default();
    let big = 9_007_199_254_740_993;
    for id in [1, 2, 1, 3] {
        e.update(&chat(id, if id == 3 { big - 1 } else { big }));
    }
    {
        let mut unsupported = chat(4, big);
        unsupported["chat"]["type"] = json!({"@type":"chatTypeSecret"});
        e.update(&unsupported);
    }
    e.update(&chat(5, 0));
    assert!(e.take_requests().is_empty());
    e.start();
    e.request(Request::MoreChats);
    let first = e.take_requests();
    assert_eq!(first.len(), 2);
    assert!(first.iter().any(|r| kind(r) == "getMe"));
    let load_chats = first.iter().find(|r| kind(r) == "loadChats").unwrap();
    e.update(&json!({"@type":"ok","@extra":load_chats["@extra"]}));
    e.request(Request::MoreChats);
    let next = take(&mut e, "loadChats");
    e.update(&json!({"@type":"error","code":404,"@extra":next["@extra"]}));
    let s = e.snapshot().unwrap();
    assert_eq!(s.chats.iter().map(|c| c.id).collect::<Vec<_>>(), [2, 1, 3]);
    assert!(!s.more_chats && !s.loading_chats);
    e.update(&json!({"@type":"updateChatPosition","chat_id":2,
        "position":{"list":{"@type":"chatListMain"},"order":"0"}}));
    assert_eq!(e.chats[&2].order, 0);
    assert!(e.snapshot().is_none());
    e.published = None;
    assert_eq!(e.snapshot().unwrap().chats.len(), 2);
    assert!(e.snapshot().is_none());
}

#[test]
fn switched_chats_and_latest_ignore_stale_history() {
    let (mut e, old) = opened();
    e.update(&chat(2, 10));
    e.request(Request::Open(2));
    let newer = take(&mut e, "getChatHistory");
    e.request(Request::Latest(2));
    let latest = take(&mut e, "getChatHistory");
    page(&mut e, &old, vec![message(1, 5)]);
    page(&mut e, &newer, vec![message(2, 4)]);
    assert!(e.messages.is_empty() && e.history.is_some());
    e.update(&json!({"@type":"updateNewMessage","message":message(2, 6)}));
    e.update(
        &json!({"@type":"updateMessageContent","chat_id":2,"message_id":3,
        "new_content":{"@type":"messageText","text":{"text":"Edited"}}}),
    );
    e.update(&json!({"@type":"updateDeleteMessages","chat_id":2,"message_ids":[4]}));
    page(
        &mut e,
        &latest,
        vec![message(2, 6), message(2, 4), message(2, 3)],
    );
    e.update(
        &json!({"@type":"updateUser","user":{"id":10,"first_name":"Test","last_name":"User"}}),
    );
    let s = e.snapshot().unwrap();
    assert_eq!(s.messages.iter().map(|m| m.id).collect::<Vec<_>>(), [3, 6]);
    assert_eq!(&*s.messages[0].text, "Edited");
    assert_eq!(&*s.messages[0].sender, "Test User");
    assert!(e.take_requests().is_empty());
}

#[test]
fn sliding_history_can_return_to_latest() {
    let (mut e, mut request) = opened();
    for n in (1..=7).rev() {
        let end = n * PAGE as i64;
        let messages = (end - PAGE as i64 + 1..=end)
            .rev()
            .map(|id| message(1, id))
            .collect();
        page(&mut e, &request, messages);
        e.request(Request::Older(1));
        request = take(&mut e, "getChatHistory");
        assert_eq!(number(&request["from_message_id"]), end - PAGE as i64 + 1);
        assert!(e.messages.len() <= WINDOW);
    }
    page(&mut e, &request, vec![]);
    assert!(e.detached && !e.older);
    e.request(Request::Latest(1));
    request = take(&mut e, "getChatHistory");
    assert_eq!(request["from_message_id"], 0);
    page(&mut e, &request, vec![message(1, 400)]);
    assert_eq!(e.messages.keys().copied().collect::<Vec<_>>(), [400]);
    assert!(!e.detached);
}

#[test]
fn read_typing_and_send_require_explicit_valid_targets() {
    let (mut e, r) = opened();
    page(&mut e, &r, vec![message(1, 5), message(1, 4)]);
    e.request(Request::Read {
        chat: 2,
        ids: vec![5],
    });
    e.request(Request::Send {
        chat: 2,
        text: "Sample".into(),
    });
    e.request(Request::Attach {
        chat: 1,
        path: "missing".into(),
        photo: true,
        caption: String::new(),
    });
    assert!(e.take_requests().is_empty());
    e.request(Request::Read {
        chat: 1,
        ids: vec![4, 4, 9],
    });
    let read = take(&mut e, "viewMessages");
    assert_eq!(read["message_ids"], json!([4]));
    assert_eq!(read["force_read"], false);
    e.request(Request::Read {
        chat: 1,
        ids: vec![4],
    });
    assert!(e.take_requests().is_empty());
    e.request(Request::Typing(1));
    e.request(Request::Typing(1));
    assert_eq!(e.take_requests().len(), 1);
    e.update(&json!({"@type":"updateChatPermissions","chat_id":1,
        "permissions":{"can_send_basic_messages":false}}));
    e.request(Request::Send {
        chat: 1,
        text: "Sample".into(),
    });
    assert!(e.take_requests().is_empty());
}

#[test]
fn send_completion_replaces_pending_even_with_late_reply() {
    for failed in [true, false] {
        let (mut e, _) = opened();
        e.request(Request::Send {
            chat: 1,
            text: "Sample".into(),
        });
        let send = take(&mut e, "sendMessage");
        let mut pending = message(1, 7);
        pending["is_outgoing"] = json!(true);
        pending["sending_state"] = json!({"@type":"messageSendingStatePending"});
        e.update(&json!({"@type":"updateNewMessage","message":pending}));
        assert!(e.messages[&7].row.pending);
        let mut done = message(1, 8);
        done["is_outgoing"] = json!(true);
        let ty = if failed {
            "updateMessageSendFailed"
        } else {
            "updateMessageSendSucceeded"
        };
        e.update(&json!({"@type":ty,"message":done,"old_message_id":7}));
        pending["@extra"] = send["@extra"].clone();
        e.update(&pending);
        assert_eq!(e.messages.len(), 1);
        assert!(!e.messages[&8].row.pending);
        assert_eq!(e.messages[&8].row.failed, failed);
    }
}

#[test]
fn edits_do_not_unlock_restricted_media() {
    let doc = json!({"@type":"messageDocument","document":{"document":{
        "id":1,"size":100,"local":{"can_be_downloaded":true}}}});
    for guard in [
        json!({}),
        json!({"can_be_saved":false}),
        json!({"can_be_saved":true,"self_destruct_type":{"@type":"messageSelfDestructTypeImmediately"}}),
        json!({"can_be_saved":true,"self_destruct_in":2.5}),
        json!({"can_be_saved":true,"ephemeral_content":{}}),
    ] {
        let mut raw = message(1, 7);
        raw.as_object_mut()
            .unwrap()
            .extend(guard.as_object().unwrap().clone());
        raw["content"] = doc.clone();
        let mut m = Entry::new(&raw);
        assert!(m.row.attachment.is_none());
        m.edit(&doc);
        assert!(m.row.attachment.is_none());
    }
    let mut raw = message(1, 8);
    raw["can_be_saved"] = json!(true);
    let mut m = Entry::new(&raw);
    m.edit(&doc);
    assert!(m.row.attachment.is_some());
}

#[test]
fn download_update_propagates_valid_progress_without_completing() {
    let (mut e, hist) = opened();
    let mut raw = message(1, 44);
    raw["can_be_saved"] = json!(true);
    raw["content"] = json!({"@type":"messageDocument","document":{"document":{
        "id":7,"size":100,"file_name":"sample.txt",
        "local":{"can_be_downloaded":true}
    }}});
    page(&mut e, &hist, vec![raw]);
    e.request(Request::Download {
        chat: 1,
        message: 44,
    });
    assert!(matches!(
        e.messages[&44].row.attachment.as_ref().unwrap().status,
        Transfer::Downloading
    ));
    e.update(&json!({"@type":"updateFile","file":{
        "id":7,"size":100,"local":{"downloaded_size":25}
    }}));
    let attachment = e.messages[&44].row.attachment.as_ref().unwrap();
    assert!(matches!(attachment.status, Transfer::Downloading));
    assert_eq!(attachment.progress, Some(25));
}

#[test]
fn failed_download_reply_clears_pending_and_allows_one_retry() {
    let (mut e, hist) = opened();
    let mut raw = message(1, 44);
    raw["can_be_saved"] = json!(true);
    raw["content"] = json!({"@type":"messageDocument","document":{"document":{
        "id":7,"size":100,"local":{"can_be_downloaded":true}
    }}});
    page(&mut e, &hist, vec![raw]);
    e.request(Request::Download {
        chat: 1,
        message: 44,
    });
    let first = take(&mut e, "downloadFile");
    e.request(Request::Download {
        chat: 1,
        message: 44,
    });
    assert!(e.take_requests().is_empty());
    assert!(matches!(
        e.messages[&44].row.attachment.as_ref().unwrap().status,
        Transfer::Downloading
    ));

    e.update(&json!({"@type":"error","@extra":first["@extra"],"code":500}));
    assert!(matches!(
        e.messages[&44].row.attachment.as_ref().unwrap().status,
        Transfer::Failed
    ));
    e.request(Request::Download {
        chat: 1,
        message: 44,
    });
    let retry = take(&mut e, "downloadFile");
    assert_eq!(first["@extra"], retry["@extra"]);
    assert_eq!(retry["file_id"], 7);
}

#[test]
fn download_rejects_message_request_for_non_active_chat() {
    let (mut e, hist) = opened();
    let mut raw = message(1, 44);
    raw["can_be_saved"] = json!(true);
    raw["content"] = json!({"@type":"messageDocument","document":{"document":{
        "id":7,"size":100,"local":{"can_be_downloaded":true}
    }}});
    page(&mut e, &hist, vec![raw]);
    e.update(&chat(2, 10));
    e.request(Request::Open(2));
    let opened = e.take_requests();
    assert!(opened.iter().any(|v| kind(v) == "openChat"));
    assert!(e.messages.is_empty());

    e.request(Request::Download {
        chat: 2,
        message: 44,
    });

    assert!(e.take_requests().is_empty());
    assert!(e.messages.is_empty());
}

#[test]
fn notification_option_is_explicit_and_fails_closed() {
    let (mut e, _) = opened();
    assert!(!e.notifications);
    e.request(Request::Notifications(true));
    let r = take(&mut e, "setOption");
    assert_eq!(r["name"], "notification_group_count_max");
    assert_eq!(r["value"]["value"], 5);
    e.update(&json!({"@type":"error","@extra":r["@extra"],"message":"Synthetic error"}));
    assert!(!e.notifications);
    assert!(!e.notice.unwrap().contains("Synthetic"));
    e.request(Request::Notifications(false));
    assert_eq!(take(&mut e, "setOption")["value"]["value"], 0);
}

#[test]
fn metadata_read_outbox_edited_muted_and_sanitized_attachment() {
    let mut e = Engine::default();
    let mut c = chat(1, 20);
    c["chat"]["last_read_outbox_message_id"] = json!(5);
    c["chat"]["notification_settings"] = json!({"use_default_mute_for": false, "mute_for": 3600});
    c["chat"]["last_message"] = json!({
        "id": 10,
        "date": 1_700_000_000,
        "is_outgoing": true,
        "content": {"@type": "messageText", "text": {"text": "Latest"}}
    });
    e.update(&c);
    e.start();
    e.request(Request::Open(1));
    let req = take(&mut e, "getChatHistory");
    let mut m1 = message(1, 5);
    m1["date"] = json!(1_699_999_900);
    m1["edit_date"] = json!(1_699_999_950);
    m1["is_outgoing"] = json!(true);
    let mut m2 = message(1, 10);
    m2["date"] = json!(1_700_000_000);
    m2["is_outgoing"] = json!(true);
    m2["can_be_saved"] = json!(true);
    m2["content"] = json!({
        "@type": "messageDocument",
        "document": {
            "file_name": "../../evil\u{202e}.txt",
            "mime_type": "text/plain",
            "document": {"id": 9, "size": 12, "local": {"can_be_downloaded": true}}
        }
    });
    page(&mut e, &req, vec![m2, m1]);
    let s = e.snapshot().unwrap();
    assert!(s.chats[0].muted);
    assert_eq!(s.chats[0].last_date, 1_700_000_000);
    assert!(s.chats[0].last_outgoing);
    assert!(!s.chats[0].last_read);
    assert!(s.messages[0].edited);
    assert!(s.messages[0].read);
    assert!(!s.messages[1].read);
    assert_eq!(
        s.messages[1]
            .attachment
            .as_ref()
            .unwrap()
            .file_name
            .as_deref(),
        Some("evil.txt")
    );
    // Outbox read update marks message 10 and chat preview as read.
    e.update(&json!({"@type":"updateChatReadOutbox","chat_id":1,"last_read_outbox_message_id":10}));
    e.update(&json!({"@type":"updateMessageEdited","chat_id":1,"message_id":10,"edit_date":1_700_000_100}));
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert!(s2.chats[0].last_read);
    assert!(s2.messages[1].read);
    assert!(s2.messages[1].edited);
}

#[test]
fn edit_and_delete_require_outgoing_settled_message_in_active_chat() {
    let (mut e, req) = opened();
    let mut incoming = message(1, 3);
    incoming["is_outgoing"] = json!(false);
    let mut outgoing = message(1, 5);
    outgoing["is_outgoing"] = json!(true);
    page(&mut e, &req, vec![outgoing, incoming]);

    // Reject incoming or wrong chat or blank text.
    e.request(Request::Edit {
        chat: 1,
        message: 3,
        text: "Nope".into(),
    });
    e.request(Request::Edit {
        chat: 2,
        message: 5,
        text: "Nope".into(),
    });
    e.request(Request::Edit {
        chat: 1,
        message: 5,
        text: "   ".into(),
    });
    e.request(Request::Delete {
        chat: 1,
        message: 3,
    });
    assert!(e.take_requests().is_empty());

    // Valid edit emits editMessageText.
    e.request(Request::Edit {
        chat: 1,
        message: 5,
        text: "Updated".into(),
    });
    let edit_req = take(&mut e, "editMessageText");
    assert_eq!(edit_req["chat_id"], 1);
    assert_eq!(edit_req["message_id"], 5);
    assert_eq!(edit_req["input_message_content"]["text"]["text"], "Updated");

    // Valid delete emits deleteMessages with revoke=true.
    e.request(Request::Delete {
        chat: 1,
        message: 5,
    });
    let del_req = take(&mut e, "deleteMessages");
    assert_eq!(del_req["chat_id"], 1);
    assert_eq!(del_req["message_ids"], json!([5]));
    assert_eq!(del_req["revoke"], true);
}

#[test]
fn resend_requires_retryable_failed_message_and_resends_original_id() {
    let (mut e, req) = opened();
    let mut failed = message(1, 55);
    failed["is_outgoing"] = json!(true);
    failed["sending_state"] = json!({
        "@type":"messageSendingStateFailed","can_retry":true,"retry_after":0
    });
    page(&mut e, &req, vec![failed]);
    e.request(Request::Resend {
        chat: 1,
        message: 55,
    });
    let resend = take(&mut e, "resendMessages");
    assert_eq!(resend["chat_id"], 1);
    assert_eq!(resend["message_ids"], json!([55]));
    assert!(resend["quote"].is_null());
    assert_eq!(resend["paid_message_star_count"], 0);

    let mut waiting = message(1, 57);
    waiting["is_outgoing"] = json!(true);
    waiting["sending_state"] = json!({
        "@type":"messageSendingStateFailed","can_retry":true,"retry_after":60
    });
    e.update(&json!({"@type":"updateNewMessage","message":waiting}));
    assert!(
        !e.messages
            .get(&57)
            .expect("waiting failed message")
            .row
            .retry_allowed
    );
    e.request(Request::Resend {
        chat: 1,
        message: 57,
    });
    assert!(e.take_requests().is_empty());

    let mut blocked = message(1, 56);
    blocked["is_outgoing"] = json!(true);
    blocked["sending_state"] = json!({
        "@type":"messageSendingStateFailed","can_retry":false,"retry_after":0
    });
    e.update(&json!({"@type":"updateNewMessage","message":blocked}));
    e.request(Request::Resend {
        chat: 1,
        message: 56,
    });
    assert!(e.take_requests().is_empty());
    assert_eq!(e.notice, Some("This message can’t be retried yet."));
}

#[test]
fn channels_are_accepted_muted_independently_and_resolve_sender() {
    let mut e = Engine::default();
    let channel_chat = json!({"@type":"updateNewChat","chat":{
        "id":90,"title":"TeleRush News",
        "type":{"@type":"chatTypeSupergroup","supergroup_id":7,"is_channel":true},
        "permissions":{"can_send_basic_messages":false},
        "notification_settings":{"use_default_mute_for":true,"mute_for":0},
        "positions":[{"list":{"@type":"chatListMain"},"order":"100"}]
    }});
    e.update(&channel_chat);
    e.update(&json!({"@type":"updateSupergroup","supergroup":{
        "id":7,"is_channel":true,"is_forum":false,"member_count":1250
    }}));
    e.update(&json!({"@type":"updateScopeNotificationSettings",
        "scope":{"@type":"notificationSettingsScopeChannelChats"},
        "notification_settings":{"mute_for":3600}
    }));
    let s = e.snapshot().unwrap();
    let ch = s.chats.iter().find(|c| c.id == 90).unwrap();
    assert_eq!(ch.kind, ChatKind::Channel);
    assert_eq!(ch.member_count, 1250);
    assert!(ch.muted);
    assert!(!ch.can_send);

    e.request(Request::Open(90));
    let hist = take(&mut e, "getChatHistory");
    let post = json!({
        "@type":"message","chat_id":90,"id":1,"is_outgoing":false,
        "sender_id":{"@type":"messageSenderChat","chat_id":90},
        "content":{"@type":"messageText","text":{"text":"Release note"}}
    });
    page(&mut e, &hist, vec![post]);
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert_eq!(s2.messages[0].sender.as_ref(), "TeleRush News");
}

#[test]
fn forum_topics_load_filter_messages_and_send_with_thread_id() {
    let mut e = Engine::default();
    // Arrival order test: updateSupergroup before updateNewChat.
    e.update(&json!({"@type":"updateSupergroup","supergroup":{
        "id":42,"is_channel":false,"is_forum":true,"member_count":88
    }}));
    e.update(&json!({"@type":"updateNewChat","chat":{
        "id":77,"title":"Rust Community",
        "type":{"@type":"chatTypeSupergroup","supergroup_id":42,"is_channel":false},
        "permissions":{"can_send_basic_messages":true,"can_create_topics":true},
        "positions":[{"list":{"@type":"chatListMain"},"order":"200"}]
    }}));
    e.request(Request::Open(77));
    let topics_req = take(&mut e, "getForumTopics");
    assert_eq!(topics_req["chat_id"], 77);
    assert_eq!(topics_req["offset_forum_topic_id"], 0);
    e.update(&json!({
        "@type":"forumTopics",
        "@extra":topics_req["@extra"],
        "topics":[
            {
                "info":{"chat_id":77,"forum_topic_id":10,"name":"General","is_general":true,"is_closed":false},
                "unread_count":3,"is_pinned":true,
                "last_message":{"id":5,"date":200,"content":{"@type":"messageText","text":{"text":"Hi"}}}
            },
            {
                "info":{"chat_id":77,"forum_topic_id":20,"name":"Closed Topic","is_general":false,"is_closed":true},
                "unread_count":0,"is_pinned":false,
                "last_message":{"id":6,"date":100,"content":{"@type":"messageText","text":{"text":"Locked"}}}
            }
        ],
        "next_offset_date":0,"next_offset_message_id":0,"next_offset_forum_topic_id":0
    }));
    e.published = None;
    let s = e.snapshot().unwrap();
    assert_eq!(s.chats[0].kind, ChatKind::Forum);
    assert_eq!(s.chats[0].member_count, 88);
    assert!(s.chats[0].is_forum);
    assert!(s.chats[0].can_create_topics);
    assert_eq!(s.topics.len(), 2);
    assert_eq!(s.topics[0].thread_id, 10);
    assert_eq!(s.topics[0].last_message_id, 5);

    // Opening topic 10 loads forum topic history using TDLib 1.8.72 getForumTopicHistory.
    e.request(Request::OpenTopic {
        chat: 77,
        thread_id: 10,
    });
    let hist = take(&mut e, "getForumTopicHistory");
    assert_eq!(hist["forum_topic_id"], 10);
    page(
        &mut e,
        &hist,
        vec![
            json!({"@type":"message","chat_id":77,"id":1,"topic_id":{"@type":"messageTopicForum","forum_topic_id":10},"is_outgoing":false,
                "sender_id":{"@type":"messageSenderUser","user_id":10},
                "content":{"@type":"messageText","text":{"text":"Topic 10"}}}),
            json!({"@type":"message","chat_id":77,"id":2,"topic_id":{"@type":"messageTopicForum","forum_topic_id":20},"is_outgoing":false,
                "sender_id":{"@type":"messageSenderUser","user_id":10},
                "content":{"@type":"messageText","text":{"text":"Topic 20 leak"}}}),
        ],
    );
    // Live update from topic 20 must not leak into topic 10, but should update topic 20 preview & unread.
    e.update(&json!({"@type":"updateNewMessage","message":{
        "@type":"message","chat_id":77,"id":7,"date":250,
        "topic_id":{"@type":"messageTopicForum","forum_topic_id":20},"is_outgoing":false,
        "sender_id":{"@type":"messageSenderUser","user_id":10},
        "content":{"@type":"messageText","text":{"text":"Should not leak"}}
    }}));
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert_eq!(s2.active_topic, Some(10));
    assert_eq!(s2.messages.len(), 1);
    assert_eq!(s2.messages[0].text.as_ref(), "Topic 10");
    assert_eq!(s2.messages[0].topic_id, Some(10));
    let topic20 = s2.topics.iter().find(|t| t.thread_id == 20).unwrap();
    assert_eq!(topic20.preview.as_ref(), "Should not leak");
    assert_eq!(topic20.unread, 1);

    // Sending inside topic 10 carries topic_id: messageTopicForum.
    e.request(Request::Send {
        chat: 77,
        text: "Reply in topic".into(),
    });
    let send_req = take(&mut e, "sendMessage");
    assert_eq!(send_req["topic_id"]["@type"], "messageTopicForum");
    assert_eq!(send_req["topic_id"]["forum_topic_id"], 10);

    // Typing and Read inside topic 10 use TDLib 1.8.72 topic_id and forum history source.
    e.request(Request::Typing(77));
    let typing_req = take(&mut e, "sendChatAction");
    assert_eq!(typing_req["topic_id"]["forum_topic_id"], 10);
    e.request(Request::Read {
        chat: 77,
        ids: vec![1],
    });
    let read_req = take(&mut e, "viewMessages");
    assert_eq!(
        read_req["source"]["@type"],
        "messageSourceForumTopicHistory"
    );

    // Closed topic blocks send.
    e.request(Request::OpenTopic {
        chat: 77,
        thread_id: 20,
    });
    let _ = take(&mut e, "getForumTopicHistory");
    e.request(Request::Send {
        chat: 77,
        text: "Should fail".into(),
    });
    assert!(e.take_requests().is_empty());
    assert_eq!(e.notice, Some("This topic is closed."));

    // Closing topic clears messages and active_topic.
    e.request(Request::CloseTopic(77));
    e.published = None;
    let s3 = e.snapshot().unwrap();
    assert_eq!(s3.active_topic, None);
    assert!(s3.messages.is_empty());
}

#[test]
fn forum_topic_updates_search_create_pin_close_and_view_as_topics_guard() {
    let mut e = Engine::default();
    // Private chat (Saved Messages) must never become a forum on updateChatViewAsTopics.
    e.update(&json!({"@type":"updateNewChat","chat":{
        "id":1,"title":"Saved Messages",
        "type":{"@type":"chatTypePrivate","user_id":1},
        "positions":[{"list":{"@type":"chatListMain"},"order":"100"}]
    }}));
    e.update(&json!({"@type":"updateChatViewAsTopics","chat_id":1,"view_as_topics":true}));

    // Forum supergroup stays a forum even if view_as_topics toggles false.
    e.update(&json!({"@type":"updateSupergroup","supergroup":{
        "id":55,"is_channel":false,"is_forum":true,"member_count":20
    }}));
    e.update(&json!({"@type":"updateNewChat","chat":{
        "id":88,"title":"Dev Forum",
        "type":{"@type":"chatTypeSupergroup","supergroup_id":55,"is_channel":false},
        "permissions":{"can_send_basic_messages":true,"can_create_topics":true},
        "positions":[{"list":{"@type":"chatListMain"},"order":"200"}]
    }}));
    e.update(&json!({"@type":"updateChatViewAsTopics","chat_id":88,"view_as_topics":false}));
    e.published = None;
    let s0 = e.snapshot().unwrap();
    let saved = s0.chats.iter().find(|c| c.id == 1).unwrap();
    assert_eq!(saved.kind, ChatKind::Private);
    assert!(!saved.is_forum);
    let forum = s0.chats.iter().find(|c| c.id == 88).unwrap();
    assert_eq!(forum.kind, ChatKind::Forum);
    assert!(forum.is_forum);

    // JumpToMessage in a forum opens viewing_all_messages so the message is visible.
    e.request(Request::JumpToMessage {
        chat: 88,
        message_id: 500,
    });
    let _ = take(&mut e, "getChatHistory");
    e.published = None;
    let sj = e.snapshot().unwrap();
    assert!(sj.viewing_all_messages);

    // Returning to topics triggers load_topics when topics list is empty.
    e.request(Request::CloseTopic(88));
    let req = take(&mut e, "getForumTopics");
    e.update(&json!({
        "@type":"forumTopics","@extra":req["@extra"],
        "topics":[{
            "info":{"chat_id":88,"forum_topic_id":11,"name":"Announcements","is_general":false,"is_closed":false},
            "unread_count":4,"is_pinned":false,
            "last_message":{"id":99,"date":300,"content":{"@type":"messageForumTopicCreated","name":"Announcements"}}
        }],
        "next_offset_date":0,"next_offset_message_id":0,"next_offset_forum_topic_id":0
    }));

    // updateForumTopicInfo (with chat_id inside info) and updateForumTopic (with last_read_inbox_message_id).
    e.update(&json!({
        "@type":"updateForumTopicInfo",
        "info":{"chat_id":88,"forum_topic_id":11,"name":"Release Notes","is_general":false,"is_closed":false}
    }));
    e.update(&json!({
        "@type":"updateForumTopic",
        "chat_id":88,"forum_topic_id":11,"is_pinned":true,"last_read_inbox_message_id":99
    }));
    e.published = None;
    let s1 = e.snapshot().unwrap();
    assert_eq!(s1.topics[0].name.as_ref(), "Release Notes");
    assert_eq!(s1.topics[0].preview.as_ref(), "Topic created");
    assert!(s1.topics[0].pinned);
    assert_eq!(s1.topics[0].unread, 0);

    // SearchTopics sends query in getForumTopics.
    e.request(Request::SearchTopics {
        chat: 88,
        query: "bug".into(),
    });
    let sreq = take(&mut e, "getForumTopics");
    assert_eq!(sreq["query"], "bug");

    // CreateTopic sends createForumTopic and opens the newly created topic.
    e.request(Request::CreateTopic {
        chat: 88,
        name: "Bug Reports".into(),
    });
    let creq = take(&mut e, "createForumTopic");
    assert_eq!(creq["name"], "Bug Reports");
    e.update(&json!({
        "@type":"forumTopicInfo","@extra":creq["@extra"],
        "chat_id":88,"forum_topic_id":33,"name":"Bug Reports","is_general":false,"is_closed":false
    }));
    let hist = take(&mut e, "getForumTopicHistory");
    assert_eq!(hist["forum_topic_id"], 33);
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert_eq!(s2.active_topic, Some(33));
    assert!(
        s2.topics
            .iter()
            .any(|t| t.thread_id == 33 && t.name.as_ref() == "Bug Reports")
    );

    // Pin & close topic requests send TDLib 1.8.72 forum_topic_id.
    e.request(Request::ToggleTopicPinned {
        chat: 88,
        thread_id: 33,
        pinned: true,
    });
    let preq = take(&mut e, "toggleForumTopicIsPinned");
    assert_eq!(preq["forum_topic_id"], 33);
    assert_eq!(preq["is_pinned"], true);

    e.request(Request::ToggleTopicClosed {
        chat: 88,
        thread_id: 33,
        closed: true,
    });
    let clreq = take(&mut e, "toggleForumTopicIsClosed");
    assert_eq!(clreq["forum_topic_id"], 33);
    assert_eq!(clreq["is_closed"], true);
}

#[test]
fn pin_mute_and_unread_requests_sync_to_tdlib() {
    let mut e = Engine::default();
    e.update(&chat(1, 100));
    e.request(Request::SetPinned {
        chat: 1,
        pinned: true,
    });
    let pin_req = take(&mut e, "toggleChatIsPinned");
    assert_eq!(pin_req["chat_id"], 1);
    assert_eq!(pin_req["is_pinned"], true);

    e.request(Request::SetMuted {
        chat: 1,
        muted: true,
    });
    let mute_req = take(&mut e, "setChatNotificationSettings");
    assert_eq!(mute_req["chat_id"], 1);
    assert_eq!(mute_req["notification_settings"]["mute_for"], i32::MAX);

    e.request(Request::SetUnread {
        chat: 1,
        unread: true,
    });
    let unread_req = take(&mut e, "toggleChatIsMarkedAsUnread");
    assert_eq!(unread_req["chat_id"], 1);
    assert_eq!(unread_req["is_marked_as_unread"], true);

    let s = e.snapshot().unwrap();
    assert!(s.chats[0].pinned);
    assert!(s.chats[0].muted);
    assert!(s.chats[0].marked_unread);

    e.update(
        &json!({"@type":"updateChatIsMarkedAsUnread","chat_id":1,"is_marked_as_unread":false}),
    );
    e.published = None;
    assert!(!e.snapshot().unwrap().chats[0].marked_unread);
}

#[test]
fn reply_to_message_resolves_quote_and_sends_reply_to_field() {
    let (mut e, hist) = opened();
    page(
        &mut e,
        &hist,
        vec![
            json!({"@type":"message","chat_id":1,"id":10,"is_outgoing":false,
                "sender_id":{"@type":"messageSenderUser","user_id":10},
                "content":{"@type":"messageText","text":{"text":"Original question"}}}),
            json!({"@type":"message","chat_id":1,"id":11,"is_outgoing":true,
                "reply_to":{"@type":"messageReplyToMessage","message_id":10},
                "sender_id":{"@type":"messageSenderUser","user_id":1},
                "content":{"@type":"messageText","text":{"text":"Answer here"}}}),
        ],
    );
    e.published = None;
    let s = e.snapshot().unwrap();
    let reply = s.messages[1].reply_to.as_ref().expect("missing reply_to");
    assert_eq!(reply.message_id, 10);
    assert_eq!(reply.snippet.as_ref(), "Original question");

    e.request(Request::Reply {
        chat: 1,
        reply_to: 10,
        text: "Follow-up".into(),
    });
    let req = take(&mut e, "sendMessage");
    assert_eq!(req["reply_to"]["@type"], "inputMessageReplyToMessage");
    assert_eq!(req["reply_to"]["message_id"], 10);
}

#[test]
fn pinned_message_loads_and_clears_on_unpin() {
    let mut e = Engine::default();
    e.update(&chat(1, 20));
    e.request(Request::Open(1));
    let reqs = e.take_requests();
    let pinned_req = reqs
        .iter()
        .find(|v| kind(v) == "getChatPinnedMessage")
        .expect("expected getChatPinnedMessage");
    e.update(&json!({
        "@type":"message","@extra":pinned_req["@extra"],
        "chat_id":1,"id":55,"is_outgoing":false,
        "sender_id":{"@type":"messageSenderUser","user_id":10},
        "content":{"@type":"messageText","text":{"text":"Important notice"}}
    }));
    let s = e.snapshot().unwrap();
    assert_eq!(
        s.pinned_message.as_ref().map(|p| p.snippet.as_ref()),
        Some("Important notice")
    );
    e.update(&json!({
        "@type":"updateMessageIsPinned","chat_id":1,"message_id":55,"is_pinned":false
    }));
    e.published = None;
    assert!(e.snapshot().unwrap().pinned_message.is_none());
}

#[test]
fn forward_message_emits_forward_messages_request() {
    let (mut e, hist) = opened();
    e.update(&chat(2, 10));
    page(&mut e, &hist, vec![message(1, 7)]);
    e.request(Request::Forward {
        from_chat: 1,
        message_id: 7,
        to_chat: 2,
    });
    let req = take(&mut e, "forwardMessages");
    assert_eq!(req["from_chat_id"], 1);
    assert_eq!(req["chat_id"], 2);
    assert_eq!(req["message_ids"], json!([7]));
}

#[test]
fn message_reactions_parse_update_and_toggle() {
    let (mut e, hist) = opened();
    page(&mut e, &hist, vec![message(1, 9)]);
    e.update(&json!({
        "@type":"updateMessageInteractionInfo",
        "chat_id":1,"message_id":9,
        "interaction_info":{"reactions":{"reactions":[
            {"type":{"@type":"reactionTypeEmoji","emoji":"👍"},"total_count":2,"is_chosen":false}
        ]}}
    }));
    e.published = None;
    let s = e.snapshot().unwrap();
    assert_eq!(s.messages[0].reactions.len(), 1);
    assert_eq!(s.messages[0].reactions[0].count, 2);

    e.request(Request::ToggleReaction {
        chat: 1,
        message_id: 9,
        emoji: "👍".into(),
        add: true,
    });
    let add_req = take(&mut e, "addMessageReaction");
    assert_eq!(add_req["reaction_type"]["emoji"], "👍");
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert_eq!(s2.messages[0].reactions[0].count, 3);
    assert!(s2.messages[0].reactions[0].chosen);

    e.request(Request::ToggleReaction {
        chat: 1,
        message_id: 9,
        emoji: "👍".into(),
        add: false,
    });
    let _ = take(&mut e, "removeMessageReaction");
    e.published = None;
    assert_eq!(e.snapshot().unwrap().messages[0].reactions[0].count, 2);
}

#[test]
fn global_search_queries_tdlib_and_populates_hits() {
    let mut e = Engine::default();
    e.update(&chat(1, 20));
    e.request(Request::GlobalSearch("needle".into()));
    let req = take(&mut e, "searchMessages");
    assert_eq!(req["query"], "needle");
    e.update(&json!({
        "@type":"foundMessages","@extra":req["@extra"],
        "messages":[{
            "@type":"message","chat_id":1,"id":42,"date":1234,"is_outgoing":false,
            "sender_id":{"@type":"messageSenderUser","user_id":10},
            "content":{"@type":"messageText","text":{"text":"Found needle here"}}
        }]
    }));
    let s = e.snapshot().unwrap();
    assert!(!s.searching_global);
    assert_eq!(s.global_search_results.len(), 1);
    assert_eq!(s.global_search_results[0].message_id, 42);
    assert_eq!(
        s.global_search_results[0].snippet.as_ref(),
        "Found needle here"
    );

    e.request(Request::ClearGlobalSearch);
    e.published = None;
    assert!(e.snapshot().unwrap().global_search_results.is_empty());
}

#[test]
fn rich_media_parses_poll_voice_video_and_sticker() {
    let poll = parse_rich_media(&json!({
        "@type":"messagePoll",
        "poll":{
            "question":{"text":"Favorite OS?"},
            "options":[
                {"text":{"text":"macOS"},"voter_count":4,"vote_percentage":50},
                {"text":{"text":"Linux"},"voter_count":4,"vote_percentage":50}
            ],
            "total_voter_count":8,
            "is_closed":false
        }
    }));
    assert!(matches!(
        poll,
        Some(RichMedia::Poll {
            total_voters: 8,
            ..
        })
    ));

    assert_eq!(
        parse_rich_media(&json!({"@type":"messageVoiceNote","voice_note":{"duration":75}})),
        Some(RichMedia::Voice { duration_secs: 75 })
    );
    assert_eq!(
        parse_rich_media(&json!({"@type":"messageVideoNote","video_note":{"duration":12}})),
        Some(RichMedia::Video {
            duration_secs: 12,
            is_note: true
        })
    );
    assert_eq!(
        parse_rich_media(&json!({"@type":"messageSticker","sticker":{"emoji":"🌿"}})),
        Some(RichMedia::Sticker {
            emoji: "🌿".into()
        })
    );
}

#[test]
fn jump_to_message_requests_centered_history_and_tracks_target() {
    let mut e = Engine::default();
    e.update(&chat(1, 20));
    e.request(Request::JumpToMessage {
        chat: 1,
        message_id: 500,
    });
    let reqs = e.take_requests();
    assert!(
        reqs.iter()
            .any(|r| kind(r) == "openChat" && r["chat_id"] == 1)
    );
    let hist = reqs
        .iter()
        .find(|r| kind(r) == "getChatHistory")
        .expect("getChatHistory for jump");
    assert_eq!(hist["from_message_id"], 500);
    assert_eq!(hist["offset"], -15);
    assert_eq!(hist["limit"], 40);

    page(
        &mut e,
        hist,
        vec![message(1, 499), message(1, 500), message(1, 501)],
    );
    let s = e.snapshot().unwrap();
    assert_eq!(s.jump_target, Some(500));
    assert!(s.detached);
    assert_eq!(
        s.messages.iter().map(|m| m.id).collect::<Vec<_>>(),
        vec![499, 500, 501]
    );

    e.request(Request::Latest(1));
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert_eq!(s2.jump_target, None);
    assert!(!s2.detached);
}

#[test]
fn connection_state_and_user_status_updates_propagate() {
    let mut e = Engine::default();
    e.update(&chat(1, 20));
    e.update(&json!({
        "@type":"updateConnectionState",
        "state":{"@type":"connectionStateWaitingForNetwork"}
    }));
    e.update(&json!({
        "@type":"updateUserStatus",
        "user_id":1,
        "status":{"@type":"userStatusOnline","expires":9999}
    }));
    let s = e.snapshot().unwrap();
    assert_eq!(s.connection, ConnectionState::WaitingForNetwork);
    assert!(s.chats[0].online);
    assert_eq!(s.chats[0].status.as_ref(), "Online");

    e.update(&json!({
        "@type":"updateConnectionState",
        "state":{"@type":"connectionStateReady"}
    }));
    e.update(&json!({
        "@type":"updateUserStatus",
        "user_id":1,
        "status":{"@type":"userStatusRecently"}
    }));
    e.published = None;
    let s2 = e.snapshot().unwrap();
    assert_eq!(s2.connection, ConnectionState::Ready);
    assert!(!s2.chats[0].online);
    assert_eq!(s2.chats[0].status.as_ref(), "Last seen recently");
}

#[test]
fn search_contacts_public_chat_open_user_and_join_leave() {
    let mut e = Engine::default();
    e.update(&json!({"@type":"updateUser","user":{"id":42,"first_name":"Budi","last_name":"S"}}));
    e.request(Request::SearchContacts("@telerush_news".into()));
    let reqs = e.take_requests();
    let contacts = reqs.iter().find(|r| kind(r) == "searchContacts").unwrap();
    let pubchat = reqs.iter().find(|r| kind(r) == "searchPublicChat").unwrap();
    assert_eq!(pubchat["username"], "telerush_news");

    e.update(&json!({"@type":"users","@extra":contacts["@extra"],"user_ids":[42]}));
    e.update(&json!({
        "@type":"chat","@extra":pubchat["@extra"],
        "id":99,"title":"TeleRush News",
        "type":{"@type":"chatTypeSupergroup","supergroup_id":5,"is_channel":true,"username":"telerush_news"},
        "positions":[]
    }));
    let s = e.snapshot().unwrap();
    assert!(!s.searching_contacts);
    assert_eq!(s.contact_results.len(), 2);
    assert_eq!(s.contact_results[0].chat_id, 99);
    assert_eq!(s.contact_results[1].user_id, 42);
    assert_eq!(s.contact_results[1].title.as_ref(), "Budi S");

    e.request(Request::OpenUser(42));
    let open_user = take(&mut e, "createPrivateChat");
    assert_eq!(open_user["user_id"], 42);
    e.update(&json!({
        "@type":"chat","@extra":open_user["@extra"],
        "id":420,"title":"Budi S",
        "type":{"@type":"chatTypePrivate","user_id":42},
        "positions":[{"list":{"@type":"chatListMain"},"order":"10"}]
    }));
    assert_eq!(e.active, Some(420));

    e.request(Request::LeaveChat(99));
    let leave = take(&mut e, "leaveChat");
    assert_eq!(leave["chat_id"], 99);
    assert!(e.chats[&99].row.not_joined);

    e.request(Request::JoinChat(99));
    let join = take(&mut e, "joinChat");
    assert_eq!(join["chat_id"], 99);
    assert!(!e.chats[&99].row.not_joined);
}

#[test]
fn archive_server_drafts_and_saved_messages() {
    let mut e = Engine::default();
    e.start();
    let reqs = e.take_requests();
    let me = reqs.iter().find(|r| kind(r) == "getMe").unwrap();
    e.update(&json!({"@type":"user","@extra":me["@extra"],"id":777}));
    e.update(&chat(777, 15));
    e.update(&json!({
        "@type":"updateNewChat",
        "chat":{
            "id":50,"title":"Old Group",
            "type":{"@type":"chatTypeBasicGroup","basic_group_id":1},
            "positions":[{"list":{"@type":"chatListArchive"},"order":"5"}],
            "draft_message":{"input_message_text":{"text":{"text":"hello draft"}}}
        }
    }));
    let s = e.snapshot().unwrap();
    assert!(s.chats.iter().any(|c| c.id == 777 && c.saved_messages));
    let archived = s.chats.iter().find(|c| c.id == 50).unwrap();
    assert!(archived.archived);
    assert_eq!(archived.server_draft.as_deref(), Some("hello draft"));

    e.request(Request::LoadArchive);
    let load_arch = take(&mut e, "loadChats");
    assert_eq!(load_arch["chat_list"]["@type"], "chatListArchive");

    e.request(Request::SetArchived {
        chat: 50,
        archived: false,
    });
    let add_list = take(&mut e, "addChatToList");
    assert_eq!(add_list["chat_list"]["@type"], "chatListMain");
    assert!(!e.chats[&50].row.archived);

    e.request(Request::SaveDraft {
        chat: 50,
        thread_id: 0,
        text: "updated draft".into(),
    });
    let set_draft = take(&mut e, "setChatDraftMessage");
    assert_eq!(
        set_draft["draft_message"]["input_message_text"]["text"]["text"],
        "updated draft"
    );

    e.request(Request::OpenSavedMessages);
    let open = take(&mut e, "openChat");
    assert_eq!(open["chat_id"], 777);
}

#[test]
fn poll_vote_pin_message_and_utf16_entities() {
    let (mut e, hist) = opened();
    page(&mut e, &hist, vec![message(1, 20)]);

    e.request(Request::VotePoll {
        chat: 1,
        message_id: 20,
        option_ids: vec![1],
    });
    let vote = take(&mut e, "setPollAnswer");
    assert_eq!(vote["message_id"], 20);
    assert_eq!(vote["option_ids"], json!([1]));

    e.request(Request::PinMessage {
        chat: 1,
        message_id: 20,
        pin: true,
    });
    let pin = take(&mut e, "pinChatMessage");
    assert_eq!(pin["message_id"], 20);

    e.request(Request::PinMessage {
        chat: 1,
        message_id: 20,
        pin: false,
    });
    let unpin = take(&mut e, "unpinChatMessage");
    assert_eq!(unpin["message_id"], 20);

    // Emoji surrogate pair test: "🌿 " is 3 UTF-16 code units (4 + 1 = 5 UTF-8 bytes).
    let entities = parse_entities(&json!({
        "@type":"messageText",
        "text":{
            "text":"🌿 bold link",
            "entities":[
                {"offset":3,"length":4,"type":{"@type":"textEntityTypeBold"}},
                {"offset":8,"length":4,"type":{"@type":"textEntityTypeTextUrl","url":"https://example.com"}}
            ]
        }
    }));
    assert_eq!(entities.len(), 2);
    assert_eq!(entities[0].offset, 5);
    assert_eq!(entities[0].length, 4);
    assert_eq!(entities[0].kind, EntityKind::Bold);
    assert_eq!(entities[1].offset, 10);
    assert_eq!(entities[1].length, 4);
    assert_eq!(
        entities[1].kind,
        EntityKind::TextUrl("https://example.com".into())
    );

    let built = build_formatted_text("hi **bold** *it* `cd` ```pre```");
    assert_eq!(built["text"], "hi bold it cd pre");
    assert_eq!(built["entities"].as_array().unwrap().len(), 4);
    assert_eq!(built["entities"][0]["type"]["@type"], "textEntityTypeBold");
    assert_eq!(
        built["entities"][1]["type"]["@type"],
        "textEntityTypeItalic"
    );
    assert_eq!(built["entities"][2]["type"]["@type"], "textEntityTypeCode");
    assert_eq!(built["entities"][3]["type"]["@type"], "textEntityTypePre");
}
