use super::*;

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
    for ty in [
        json!({"@type":"chatTypeSecret"}),
        json!({"@type":"chatTypeSupergroup","is_channel":true}),
    ] {
        let mut unsupported = chat(4, big);
        unsupported["chat"]["type"] = ty;
        e.update(&unsupported);
    }
    e.update(&chat(5, 0));
    assert!(e.take_requests().is_empty());
    e.start();
    e.request(Request::MoreChats);
    let first = e.take_requests();
    assert_eq!(first.len(), 1);
    assert_eq!(kind(&first[0]), "loadChats");
    e.update(&json!({"@type":"ok","@extra":first[0]["@extra"]}));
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
    });
    assert!(e.take_requests().is_empty());
    e.request(Request::Read {
        chat: 1,
        ids: vec![4, 4, 9],
    });
    let read = take(&mut e, "viewMessages");
    assert_eq!(read["message_ids"], json!([4]));
    assert_eq!(read["force_read"], false);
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
