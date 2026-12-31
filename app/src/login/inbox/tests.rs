use super::super::*;
use super::platform::*;
use super::state::*;
use crate::ui::filters::Folder;
use crate::ui::format::{
    MIB, format_bytes, format_divider_date, format_sidebar_date, format_time_hhmm, initials,
    now_unix,
};
use crate::ui::rich_text::{InlineSpan, RichBlock, parse_rich_blocks};
use rune::{Env, KeyEvent, Pixels, Runtime};
use std::sync::mpsc::{Receiver, TryRecvError};
use telerush_rune::diagnostics;
use telerush_rune::messaging::{
    Attachment, Chat, ChatKind, ConnectionState, ContactHit, EntityKind, ForumTopic, Message,
    ReplyInfo, Request, RichMedia, Snapshot, TextEntity, Transfer, load_image_preview,
};

fn frame(rt: &mut Runtime<Login>) {
    rt.frame(0.016);
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

fn key(rt: &mut Runtime<Login>, key: Key) {
    rt.key(KeyEvent::from(key));
    frame(rt);
}

fn event(rt: &mut Runtime<Login>, active: Option<i64>) {
    let mut snapshot = Snapshot {
        active,
        more_history: true,
        more_chats: true,
        chats: (1..=2)
            .map(|id| Chat {
                id,
                title: format!("Chat {id}").into(),
                preview: "Hello".into(),
                unread: 1,
                can_send: true,
                can_document: true,
                can_photo: true,
                ..Chat::default()
            })
            .collect(),
        ..Snapshot::default()
    };
    if active.is_some() {
        snapshot.messages.push(Message {
            id: 11,
            sender: "Sam".into(),
            text: "Hello 🌎".into(),
            attachment: Some(Attachment {
                label: "file.txt".into(),
                file_name: Some("notes.txt".into()),
                mime_type: Some("text/plain".into()),
                dimensions: None,
                file_id: 1,
                size: 42,
                status: Transfer::Available,
                progress: None,
                saved_path: None,
                local_path: None,
            }),
            ..Message::default()
        });
        snapshot.messages.push(Message {
            id: 12,
            outgoing: true,
            text: "Thanks!".into(),
            ..Message::default()
        });
    }
    rt.update(move |s, tx| s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx));
    frame(rt);
}

fn ready(dark: bool, size: (f32, f32)) -> (Runtime<Login>, Receiver<Command>) {
    let (tx, rx) = mpsc::channel();
    let mut s = Login::new(tx);
    s.connect();
    assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
    s.receive(Event::Ready);
    let mut rt = Runtime::new(s, view, size, Env::new(dark, 2.0));
    rt.enable_key_warnings();
    frame(&mut rt);
    event(&mut rt, None);
    (rt, rx)
}

#[test]
fn keyboard_open_send_once_and_logout_clear_live_state() {
    for dark in [false, true] {
        for size in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, rx) = ready(dark, size);
            key(&mut rt, Key::Down);
            key(&mut rt, Key::Enter);
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(2)))
            ));
            event(&mut rt, Some(2));
            key(&mut rt, Key::Text("Hello".into()));
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Typing(2)))
            ));
            let mut newline = KeyEvent::from(Key::Enter);
            newline.mods.shift = true;
            rt.key(newline);
            frame(&mut rt);
            assert_eq!(rt.state.inbox().unwrap().draft.text, "Hello\n");
            key(&mut rt, Key::Enter);
            key(&mut rt, Key::Enter);
            assert!(
                matches!(rx.try_recv(), Ok(Command::Messaging(Request::Send {chat:2, text})) if text == "Hello\n")
            );
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            key(&mut rt, Key::Text("discard".into()));
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Typing(2)))
            ));
            if size.0 < 720.0 {
                rt.click("Chats");
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::SaveDraft { chat: 2, thread_id: 0, text })) if text == "discard"
                ));
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Close))
                ));
            }
            rt.click("Account");
            rt.click("Log out");
            assert!(matches!(rx.try_recv(), Ok(Command::Logout)));
            event(&mut rt, Some(2));
            assert!(rt.state.inbox().is_none());
            assert!(rt.find("draft-2").is_none());
        }
    }
}

#[test]
fn pointer_pages_read_download_and_attachment_confirmation() {
    for dark in [false, true] {
        for size in [(1000.0, 700.0), (480.0, 640.0)] {
            let (mut rt, rx) = ready(dark, size);
            rt.click("Account");
            rt.click("Notifications: off");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Notifications(true)))
            ));
            key(&mut rt, Key::Escape);
            rt.click("Load more chats");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::MoreChats))
            ));
            rt.click("chat-1");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(1)))
            ));
            event(&mut rt, Some(1));
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            rt.click("Older");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Older(1)))
            ));
            rt.click("Latest");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Latest(1)))
            ));
            rt.window_focus(false);
            frame(&mut rt);
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            rt.update(|s, tx| s.read_visible(2, tx));
            frame(&mut rt);
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            rt.window_focus(true);
            frame(&mut rt);
            assert!(
                matches!(rx.try_recv(), Ok(Command::Messaging(Request::Read { chat: 1, ids })) if ids == [11])
            );
            rt.click("download-1-11");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Download {
                    chat: 1,
                    message: 11
                }))
            ));
            rt.click("draft-1");
            key(&mut rt, Key::Text("only here".into()));
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Typing(1)))
            ));
            if size.0 < 720.0 {
                rt.click("Chats");
                frame(&mut rt);
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::SaveDraft { chat: 1, thread_id: 0, text })) if text == "only here"
                ));
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::Close))
                ));
            }
            rt.click("chat-2");
            if size.0 >= 720.0 {
                assert!(matches!(
                    rx.try_recv(),
                    Ok(Command::Messaging(Request::SaveDraft { chat: 1, thread_id: 0, text })) if text == "only here"
                ));
            }
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Open(2)))
            ));
            event(&mut rt, Some(2));
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(rt.state.inbox().unwrap().draft.text.is_empty());
            assert_eq!(rt.state.inbox().unwrap().drafts[&1].text, "only here");
            rt.update(|s, _| {
                let Step::Ready(i) = &mut s.step else {
                    panic!()
                };
                i.file = Some(FileChoice {
                    path: "sample.jpg".into(),
                    bytes: 1024,
                    photo: true,
                    is_temp: false,
                });
            });
            frame(&mut rt);
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            rt.update(|s, _| {
                if let Step::Ready(i) = &mut s.step {
                    i.draft.text = "Nice photo".into();
                }
            });
            rt.click("Send photo");
            assert!(matches!(
                rx.try_recv(),
                Ok(Command::Messaging(Request::Attach {
                    chat: 2,
                    photo: true,
                    ref caption,
                    ..
                })) if caption == "Nice photo"
            ));
            assert!(rt.state.inbox().unwrap().draft.text.is_empty());
            rt.update(|s, tx| s.attach(2, true, tx));
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        }
    }
}

#[test]
fn pending_and_failed_open_keep_selected_chat_identity() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    assert!(rt.find("title").is_some());
    assert!(rt.find("opening").is_some());

    rt.update(|s, _| {
        let Step::Ready(i) = &mut s.step else {
            panic!()
        };
        i.snapshot.notice = Some("Synthetic open failure.");
    });
    frame(&mut rt);
    assert!(rt.find("title").is_some());
    assert!(rt.find("opening").is_some());
}

#[test]
fn downloading_attachment_keeps_transfer_element_visible() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    rt.update(|s, _| {
        let Step::Ready(inbox) = &mut s.step else {
            panic!()
        };
        let attachment = inbox.snapshot.messages[0].attachment.as_mut().unwrap();
        attachment.status = Transfer::Downloading;
        attachment.progress = Some(42);
    });
    frame(&mut rt);

    assert!(
        rt.find("transfer").is_some(),
        "timeline must render the attachment transfer-status element"
    );
}

#[test]
fn chat_accessible_label_includes_sanitized_preview_and_typing_state() {
    let chat = Chat {
        title: "A\u{202e}lice".into(),
        preview: "Hello\u{0000} there".into(),
        unread: 3,
        ..Chat::default()
    };
    assert_eq!(
        chat_accessible_label(&chat),
        "A�lice, 3 unread, Hello� there"
    );
    let typing = Chat {
        typing: true,
        ..chat
    };
    assert_eq!(chat_accessible_label(&typing), "A�lice, 3 unread, Typing…");
}

#[test]
fn opening_status_distinguishes_pending_from_failure() {
    assert_eq!(opening_status(false), "Opening chat…");
    assert_eq!(opening_status(true), "Couldn’t open this chat.");
}

#[test]
fn account_escape_and_resize_preserve_draft() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("Account");
    assert!(rt.find("Log out").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.find("Log out").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Account"))
    );
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    key(&mut rt, Key::Text("Local draft 🌿".into()));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Typing(1)))
    ));
    for size in [(420.0, 480.0), (720.0, 700.0), (1000.0, 700.0)] {
        rt.set_viewport(size, 2.0);
        frame(&mut rt);
        assert_eq!(rt.state.inbox().unwrap().draft.text, "Local draft 🌿");
        assert!(rt.find("draft-1").is_some());
        assert_eq!(rt.find("sidebar").is_some(), size.0 >= 720.0);
    }
    rt.set_system_text_scale(1.5);
    rt.set_viewport((420.0, 480.0), 2.0);
    frame(&mut rt);
    rt.update(|s, tx| {
        let Step::Ready(i) = &mut s.step else {
            panic!()
        };
        i.draft.ime(&rune::Ime::Preedit("文".into(), None, vec![]));
        s.submit_message(1, tx);
    });
    assert_eq!(rt.state.inbox().unwrap().draft.text, "Local draft 🌿");
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn attachment_only_composer_keeps_picker_error_visible() {
    for dark in [false, true] {
        let (mut rt, rx) = ready(dark, (420.0, 480.0));
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        rt.update(|s, _| {
            let Step::Ready(i) = &mut s.step else {
                panic!()
            };
            i.snapshot.chats[0].can_send = false;
            i.error = Some("Couldn’t open the file picker.");
            i.draft.text = "Do not send".into();
        });
        frame(&mut rt);
        assert!(rt.find("Attach").is_some());
        assert!(rt.find("Send").is_none());
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Couldn’t open the file picker."))
        );
        rt.update(|s, tx| s.submit_message(1, tx));
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(rt.state.inbox().unwrap().draft.text, "Do not send");
    }
}

#[test]
fn enlarged_account_and_five_line_draft_keep_actions_in_view() {
    for dark in [false, true] {
        let (mut rt, rx) = ready(dark, (420.0, 480.0));
        rt.set_system_text_scale(1.5);
        rt.update(|s, _| {
            let Step::Ready(i) = &mut s.step else {
                panic!()
            };
            i.snapshot.notifications = true;
        });
        frame(&mut rt);
        rt.click("Account");
        frame(&mut rt);
        rt.settle_all();
        frame(&mut rt);
        for control in ["Account", "Notifications: on", "Log out"] {
            let (x, y) = rt.find(control).unwrap();
            assert!(
                (0.0..420.0).contains(&x) && (0.0..480.0).contains(&y),
                "{control} center must be visible: {x}, {y}"
            );
        }
        key(&mut rt, Key::Escape);
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        rt.update(|s, _| {
            let Step::Ready(i) = &mut s.step else {
                panic!()
            };
            i.draft.text = "First line\nSecond line\nThird line\nFourth line\nFifth line".into();
        });
        frame(&mut rt);
        rt.settle_all();
        frame(&mut rt);
        let (_, input_y) = rt.find("draft-1").unwrap();
        for control in ["Attach", "Send"] {
            let (x, y) = rt.find(control).unwrap();
            assert!((0.0..420.0).contains(&x) && (input_y..480.0).contains(&y));
        }
        assert_eq!(rt.state.inbox().unwrap().draft.text.lines().count(), 5);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    }
}

// Explicit opt-in: this only constructs local state and a fake command channel.
// No auth worker, picker handle, notification service or account storage exists.
#[test]
#[ignore = "requires cached Rune headless tooling and TELERUSH_VISUAL_DIR"]
fn synthetic_visual_capture() {
    let dir =
        std::path::PathBuf::from(std::env::var("TELERUSH_VISUAL_DIR").expect("output directory"));
    std::fs::create_dir_all(&dir).unwrap();
    for dark in [false, true] {
        for (width, height) in [(1000, 700), (480, 640), (420, 480)] {
            for scene in [
                "conversation",
                "attachment",
                "error",
                "large-text",
                "account-expanded",
                "five-line-draft",
                "attachment-only-error",
            ] {
                let (mut rt, _rx) = ready(dark, (width as f32, height as f32));
                rt.click("chat-1");
                event(&mut rt, Some(1));
                rt.update(move |s, _| {
                    let Step::Ready(i) = &mut s.step else {
                        panic!()
                    };
                    i.snapshot.chats[0].title =
                        "Synthetic garden planning and weekend notes".into();
                    i.snapshot.messages[0].sender = "Test participant".into();
                    i.snapshot.messages[0].text = format!(
                        "Synthetic fixture 🌿🌎\nhttps://example.invalid/{}\n{}",
                        "long-path".repeat(12),
                        "Local text to check wrapping and reading width. ".repeat(4)
                    )
                    .into();
                    i.snapshot.messages[1].text =
                        "A grouped outgoing reply with a long URL https://example.invalid/outgoing/long-path"
                            .into();
                    i.snapshot.messages[1].pending = scene == "attachment";
                    i.snapshot.messages[1].failed = scene == "error";
                    i.draft.text = "A local draft\nwith a second line".into();
                    if scene == "attachment" {
                        i.file = Some(FileChoice {
                            path: "synthetic-garden.jpg".into(),
                            bytes: 1024,
                            photo: true,
                            is_temp: false,
                        });
                    } else if scene == "error" {
                        i.snapshot.notice = Some("Synthetic request failed. Please try again.");
                        i.snapshot.messages[1].failed = true;
                    } else if scene == "account-expanded" {
                        i.selected = None;
                        i.account_open = true;
                        i.snapshot.notifications = true;
                    } else if scene == "five-line-draft" {
                        i.draft.text =
                            "First line\nSecond line\nThird line\nFourth line\nFifth line"
                                .into();
                    } else if scene == "attachment-only-error" {
                        i.snapshot.chats[0].can_send = false;
                        i.error = Some("Couldn’t open the file picker.");
                    }
                });
                let path = dir.join(format!(
                    "{scene}-{width}x{height}-{}.png",
                    if dark { "dark" } else { "light" }
                ));
                AppSpec {
                    families: ("system-ui", "ui-monospace"),
                    ..AppSpec::without_init("Synthetic inbox", (width as f32, height as f32), view)
                }
                .with_state(rt.state)
                .args(
                    [
                        "--snap",
                        path.to_str().unwrap(),
                        "--scale",
                        "1",
                        "--theme",
                        if dark { "dark" } else { "light" },
                        "--text-scale",
                        if matches!(scene, "large-text" | "account-expanded" | "five-line-draft") {
                            "1.5"
                        } else {
                            "1"
                        },
                    ]
                    .map(String::from),
                )
                .try_run()
                .expect("headless capture must succeed");
                assert!(path.is_file());
            }
        }
    }
}

#[test]
fn format_bytes_formats_exact_and_human_readable_sizes() {
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(42), "42 B");
    assert_eq!(format_bytes(1024), "1.0 KiB");
    assert_eq!(format_bytes(2560), "2.5 KiB");
    assert_eq!(format_bytes(2 * MIB + MIB / 2), "2.5 MiB");
}

#[test]
fn appearance_cycle_preserves_draft_and_focus() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    key(&mut rt, Key::Text("keep this draft".into()));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Typing(1)))
    ));
    rt.click("Account");
    frame(&mut rt);
    assert_eq!(rt.state.config.appearance, Appearance::System);
    for expected in [Appearance::Light, Appearance::Dark, Appearance::System] {
        rt.click("Appearance");
        frame(&mut rt);
        assert_eq!(rt.state.config.appearance, expected);
        assert_eq!(rt.state.inbox().unwrap().draft.text, "keep this draft");
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| { *id == tree.focus && node.label() == Some(expected.label()) })
        );
    }
    key(&mut rt, Key::Escape);
    assert!(rt.find("Appearance").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Account"))
    );
    assert_eq!(rt.state.inbox().unwrap().draft.text, "keep this draft");
}

#[test]
fn chat_search_filters_clears_navigates_and_opens_first_match() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, tx| {
        let snapshot = Snapshot {
            more_chats: true,
            chats: vec![
                Chat {
                    id: 1,
                    title: "Alpha notes".into(),
                    preview: "Morning check".into(),
                    can_send: true,
                    ..Chat::default()
                },
                Chat {
                    id: 2,
                    title: "Garden".into(),
                    preview: "Buy basil seeds".into(),
                    can_send: true,
                    ..Chat::default()
                },
                Chat {
                    id: 3,
                    title: "Weekend plans".into(),
                    preview: "Train ticket".into(),
                    can_send: true,
                    ..Chat::default()
                },
            ],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    // Save a draft in chat 1 before filtering it out.
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, tx| {
        let mut snap = s.inbox().unwrap().snapshot.clone();
        snap.active = Some(1);
        s.receive_with_focus(Event::Inbox(Box::new(snap)), tx);
    });
    frame(&mut rt);
    key(&mut rt, Key::Text("alpha draft".into()));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Typing(1)))
    ));
    // Search by preview substring (case-insensitive).
    rt.click("search-chats");
    assert!(rt.find("Clear search").is_none());
    key(&mut rt, Key::Text("BASIL".into()));
    assert!(rt.find("chat-1").is_none());
    assert!(rt.find("chat-2").is_some());
    assert!(rt.find("chat-3").is_none());
    assert!(rt.find("Clear search").is_some());
    assert!(rt.find("Load more chats").is_some());
    // Down arrow from search focuses first filtered match; Up returns to search.
    key(&mut rt, Key::Down);
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(
        |(id, node)| *id == tree.focus && node.label().is_some_and(|l| l.starts_with("Garden"))
    ));
    key(&mut rt, Key::Up);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
    );
    // Return opens first matching chat (guarded against IME composition).
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.search.ime(&rune::Ime::Preedit("b".into(), None, vec![]));
        }
    });
    key(&mut rt, Key::Enter);
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.search
                .ime(&rune::Ime::Preedit(String::new(), None, vec![]));
        }
    });
    key(&mut rt, Key::Enter);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SaveDraft { chat: 1, thread_id: 0, text })) if text == "alpha draft"
    ));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(2)))
    ));
    assert_eq!(rt.state.inbox().unwrap().drafts[&1].text, "alpha draft");
    // Empty search results show polite notice.
    rt.click("search-chats");
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.search.text = "zzzz".into();
        }
    });
    frame(&mut rt);
    assert!(rt.find("chat-1").is_none());
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("No matching chats."))
    );
    // Escape clears non-empty query and keeps focus on search-chats.
    key(&mut rt, Key::Escape);
    assert!(rt.state.inbox().unwrap().search.text.is_empty());
    assert!(rt.find("chat-1").is_some());
    assert!(rt.find("Clear search").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
    );
    // Clear button clears query and keeps focus on search-chats.
    key(&mut rt, Key::Text("week".into()));
    assert!(rt.find("chat-3").is_some());
    assert!(rt.find("chat-1").is_none());
    rt.click("Clear search");
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().search.text.is_empty());
    assert!(rt.find("chat-1").is_some());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
    );
}

#[test]
fn in_chat_find_matches_cycles_and_resets_on_escape_and_switch() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    rt.click("Find");
    frame(&mut rt);
    assert!(rt.find("find-in-chat").is_some());
    rt.click("find-in-chat");
    key(&mut rt, Key::Text("file".into()));
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("1 of 1"))
    );
    rt.click("find-in-chat");
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.find.text = "zzzz".into();
            i.find_active = 0;
        }
    });
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("No matches"))
    );
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.find.text = "e".into();
            i.find_active = 0;
        }
    });
    frame(&mut rt);
    rt.click("Find next");
    frame(&mut rt);
    assert!(
        rt.state.inbox().unwrap().find_active > 0
            || rt.state.inbox().unwrap().find_matches(1).len() == 1
    );
    key(&mut rt, Key::Escape);
    assert!(rt.find("find-in-chat").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Find"))
    );
    // Opening Find and switching chats resets find state.
    rt.click("Find");
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().find_open);
    rt.click("chat-2");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(2)))
    ));
    assert!(!rt.state.inbox().unwrap().find_open);
}

#[test]
fn unread_filter_composes_with_search_and_shows_empty_state() {
    let (mut rt, _rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, tx| {
        let snapshot = Snapshot {
            chats: vec![
                Chat {
                    id: 1,
                    title: "Alpha".into(),
                    preview: "Read already".into(),
                    unread: 0,
                    can_send: true,
                    ..Chat::default()
                },
                Chat {
                    id: 2,
                    title: "Garden".into(),
                    preview: "New basil".into(),
                    unread: 3,
                    can_send: true,
                    ..Chat::default()
                },
            ],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Unread (1)"))
    );
    rt.click("Filter unread");
    frame(&mut rt);
    assert!(rt.find("chat-1").is_none());
    assert!(rt.find("chat-2").is_some());
    rt.click("search-chats");
    key(&mut rt, Key::Text("alpha".into()));
    assert!(rt.find("chat-1").is_none());
    assert!(rt.find("chat-2").is_none());
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("No matching chats."))
    );
    rt.click("Clear search");
    frame(&mut rt);
    assert!(rt.find("chat-2").is_some());
    // Zero unread chats shows "No unread chats."
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            for c in &mut i.snapshot.chats {
                c.unread = 0;
            }
        }
    });
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("No unread chats."))
    );
}

#[test]
fn failed_outgoing_retry_and_copy_and_char_counter() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, tx| {
        let snapshot = Snapshot {
            active: Some(1),
            chats: vec![Chat {
                id: 1,
                title: "Chat 1".into(),
                can_send: true,
                ..Chat::default()
            }],
            messages: vec![Message {
                id: 99,
                outgoing: true,
                failed: true,
                retry_allowed: true,
                text: "Try resending".into(),
                ..Message::default()
            }],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    // Copy is hidden until bubble is selected; Retry stays directly visible.
    assert!(rt.find("copy-1-99").is_none());
    rt.click("bubble-1-99");
    frame(&mut rt);
    rt.click("copy-1-99");
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Copied"))
    );
    rt.click("retry-1-99");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Resend {
            chat: 1,
            message: 99
        }))
    ));
    // Character counter appears at >= 3500 chars and limit enforced at > 4096.
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.draft.text = "a".repeat(3500);
        }
    });
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("3500 / 4,096"))
    );
    rt.update(|s, tx| {
        if let Step::Ready(i) = &mut s.step {
            i.draft.text = "a".repeat(4097);
        }
        s.submit_message(1, tx);
    });
    frame(&mut rt);
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    assert_eq!(
        rt.state.inbox().unwrap().error,
        Some("Shorten the message to 4,096 characters or fewer.")
    );
}

#[test]
fn cmd_k_and_cmd_f_shortcuts_work_wide_and_narrow() {
    for size in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, rx) = ready(false, size);
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        event(&mut rt, Some(1));
        // Cmd+F opens and focuses Find in chat.
        let mut cmd_f = KeyEvent::from(Key::Text("f".into()));
        cmd_f.mods.cmd = true;
        rt.update(|s, tx| assert!(s.on_key(&cmd_f, tx)));
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().find_open);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Find in chat"))
        );
        // Cmd+K focuses search-chats (and returns to sidebar when narrow).
        let mut cmd_k = KeyEvent::from(Key::Text("k".into()));
        cmd_k.mods.cmd = true;
        rt.update(|s, tx| assert!(s.on_key(&cmd_k, tx)));
        frame(&mut rt);
        if size.0 < 720.0 {
            assert!(rt.state.inbox().unwrap().selected.is_none());
        } else {
            assert_eq!(rt.state.inbox().unwrap().selected, Some(1));
        }
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
        );
    }
}

#[test]
fn bubble_selection_reveals_copy_and_escape_clears() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    assert!(rt.find("copy-1-11").is_none());
    rt.click("bubble-1-11");
    frame(&mut rt);
    assert_eq!(rt.state.inbox().unwrap().selected_message, Some(11));
    assert!(rt.find("copy-1-11").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.inbox().unwrap().selected_message.is_none());
    assert!(rt.find("copy-1-11").is_none());
}

#[test]
fn settings_open_close_options_notifications_and_reset() {
    for size in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, rx) = ready(false, size);
        rt.click("Settings");
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().settings_open);
        assert!(rt.find("settings-pane").is_some());
        rt.click("set-appearance-dark");
        rt.click("set-scale-large");
        rt.click("set-density-compact");
        rt.click("set-send-cmd-return");
        frame(&mut rt);
        assert_eq!(rt.state.config.appearance, Appearance::Dark);
        assert_eq!(rt.state.config.text_scale, TextScale::Large);
        assert_eq!(rt.state.config.density, Density::Compact);
        assert_eq!(rt.state.config.send_shortcut, SendShortcut::CmdReturnSends);
        rt.click("Settings notifications");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Notifications(true)))
        ));
        rt.click("Reset settings");
        frame(&mut rt);
        assert_eq!(rt.state.config.appearance, Appearance::System);
        assert_eq!(rt.state.config.text_scale, TextScale::Default);
        assert_eq!(rt.state.config.density, Density::Comfortable);
        assert_eq!(rt.state.config.send_shortcut, SendShortcut::ReturnSends);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Settings reset to defaults."))
        );
        rt.click("Done");
        frame(&mut rt);
        assert!(!rt.state.inbox().unwrap().settings_open);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Settings"))
        );
        // Cmd+, opens Settings and Escape closes back to Settings button.
        let mut cmd_comma = KeyEvent::from(Key::Text(",".into()));
        cmd_comma.mods.cmd = true;
        rt.update(|s, tx| assert!(s.on_key(&cmd_comma, tx)));
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().settings_open);
        key(&mut rt, Key::Escape);
        assert!(!rt.state.inbox().unwrap().settings_open);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Settings"))
        );
    }
}

#[test]
fn cmd_return_send_mode_inserts_newline_and_sends_on_cmd_enter() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("Settings");
    frame(&mut rt);
    rt.click("set-send-cmd-return");
    rt.click("Done");
    frame(&mut rt);
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    key(&mut rt, Key::Text("Line 1".into()));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Typing(1)))
    ));
    // Plain Return inserts newline and does NOT send.
    key(&mut rt, Key::Enter);
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    assert_eq!(rt.state.inbox().unwrap().draft.text, "Line 1\n");
    // Cmd+Return sends.
    let mut cmd_enter = KeyEvent::from(Key::Enter);
    cmd_enter.mods.cmd = true;
    rt.key(cmd_enter);
    frame(&mut rt);
    assert!(
        matches!(rx.try_recv(), Ok(Command::Messaging(Request::Send { chat: 1, text })) if text == "Line 1\n")
    );
}

#[test]
fn date_formatting_handles_today_yesterday_and_dates() {
    let now = 1_700_050_000; // Nov 15, 2023 UTC
    let same_day = now - 60;
    let yesterday = now - 86_400;
    let earlier = now - 10 * 86_400;
    assert_eq!(
        format_sidebar_date(same_day, now),
        format_time_hhmm(same_day)
    );
    assert_eq!(format_sidebar_date(yesterday, now), "Yesterday");
    assert!(format_sidebar_date(earlier, now).starts_with("Nov "));
    assert_eq!(format_divider_date(same_day, now), "Today");
    assert_eq!(format_divider_date(yesterday, now), "Yesterday");
    assert!(format_divider_date(earlier, now).contains("2023"));
}

#[test]
fn metadata_dividers_read_status_and_muted_indicator() {
    let now = now_unix();
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, tx| {
        let snapshot = Snapshot {
            active: Some(1),
            chats: vec![Chat {
                id: 1,
                title: "Chat 1".into(),
                preview: "Hello".into(),
                last_date: now,
                muted: true,
                last_outgoing: true,
                last_read: true,
                can_send: true,
                ..Chat::default()
            }],
            messages: vec![
                Message {
                    id: 1,
                    sender: "Sam".into(),
                    text: "Yesterday msg".into(),
                    date: now - 86_400,
                    ..Message::default()
                },
                Message {
                    id: 2,
                    sender: "You".into(),
                    text: "Today read".into(),
                    date: now,
                    edited: true,
                    outgoing: true,
                    read: true,
                    ..Message::default()
                },
            ],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    assert!(rt.find("muted").is_some());
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(|(_, n)| {
        n.label()
            .is_some_and(|l| l.contains("Muted") && l.contains("Read"))
    }));
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Yesterday"))
    );
    assert!(tree.nodes.iter().any(|(_, n)| n.value() == Some("Today")));
    assert!(tree.nodes.iter().any(|(_, n)| {
        n.label()
            .is_some_and(|l| l.contains("Edited") && l.contains("✓✓ Read"))
    }));
}

#[test]
fn attachment_viewer_displays_temp_text_file_and_closes_to_opener() {
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("telerush-viewer-{}", getrandom::u64().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let txt_path = dir.join("sample.txt");
    std::fs::write(&txt_path, "Hello from temp attachment!").unwrap();
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    let txt_clone = txt_path.clone();
    rt.update(move |s, tx| {
        let snapshot = Snapshot {
            active: Some(1),
            chats: vec![Chat {
                id: 1,
                title: "Chat 1".into(),
                can_send: true,
                ..Chat::default()
            }],
            messages: vec![Message {
                id: 55,
                sender: "Sam".into(),
                text: "See file".into(),
                attachment: Some(Attachment {
                    label: "Document".into(),
                    file_name: Some("sample.txt".into()),
                    mime_type: Some("text/plain".into()),
                    dimensions: None,
                    file_id: 42,
                    size: 27,
                    status: Transfer::Saved,
                    progress: None,
                    saved_path: Some(txt_clone),
                    local_path: None,
                }),
                ..Message::default()
            }],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    rt.click("view-1-55");
    frame(&mut rt);
    assert!(rt.find("attachment-viewer").is_some());
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Hello from temp attachment!"))
    );
    rt.click("Copy attachment text");
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Copied"))
    );
    key(&mut rt, Key::Escape);
    assert!(rt.find("attachment-viewer").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("View attachment"))
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sidebar_folders_sort_pin_drafts_monograms_and_width() {
    assert_eq!(initials("Garden Planning"), "GP");
    assert_eq!(initials("Alice"), "A");
    assert_eq!(initials("..."), "#");
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, tx| {
        let snapshot = Snapshot {
            chats: vec![
                Chat {
                    id: 1,
                    title: "Zebra Club".into(),
                    preview: "Last msg".into(),
                    unread: 0,
                    can_send: true,
                    ..Chat::default()
                },
                Chat {
                    id: 2,
                    title: "Alpha Notes".into(),
                    preview: "Muted chat".into(),
                    unread: 5,
                    muted: true,
                    can_send: true,
                    ..Chat::default()
                },
                Chat {
                    id: 3,
                    title: "Middle Room".into(),
                    preview: "Hello".into(),
                    unread: 2,
                    can_send: true,
                    ..Chat::default()
                },
            ],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    // Save draft on chat 1 and pin chat 1.
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, tx| {
        let mut snap = s.inbox().unwrap().snapshot.clone();
        snap.active = Some(1);
        s.receive_with_focus(Event::Inbox(Box::new(snap)), tx);
    });
    frame(&mut rt);
    key(&mut rt, Key::Text("draft note".into()));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Typing(1)))
    ));
    rt.click("Pin chat");
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().pinned.contains(&1));
    assert!(rt.find("pinned").is_some());
    // Sort cycles Recent -> UnreadFirst -> NameAsc with pinned chat 1 kept on top.
    rt.click("Sort chats");
    frame(&mut rt);
    let order_unread: Vec<i64> = rt
        .state
        .inbox()
        .unwrap()
        .filtered_chat_indices()
        .into_iter()
        .map(|idx| rt.state.inbox().unwrap().snapshot.chats[idx].id)
        .collect();
    assert_eq!(order_unread, [1, 2, 3]);
    rt.click("Sort chats");
    frame(&mut rt);
    let order_name: Vec<i64> = rt
        .state
        .inbox()
        .unwrap()
        .filtered_chat_indices()
        .into_iter()
        .map(|idx| rt.state.inbox().unwrap().snapshot.chats[idx].id)
        .collect();
    assert_eq!(order_name, [1, 2, 3]);
    // Folder filters compose cleanly.
    rt.click("Filter drafts");
    frame(&mut rt);
    assert!(rt.find("chat-1").is_some());
    assert!(rt.find("chat-2").is_none());
    assert!(rt.find("Reset filters").is_some());
    rt.click("Filter muted");
    frame(&mut rt);
    assert!(rt.find("chat-2").is_some());
    assert!(rt.find("chat-1").is_none());
    rt.click("Filter pinned");
    frame(&mut rt);
    assert!(rt.find("chat-1").is_some());
    assert!(rt.find("chat-2").is_none());
    // Reset restores All folder and clears search.
    rt.click("Reset filters");
    frame(&mut rt);
    assert_eq!(rt.state.inbox().unwrap().folder, Folder::All);
    assert!(rt.find("chat-1").is_some());
    assert!(rt.find("chat-2").is_some());
    // Sidebar width setting updates and resets to Standard.
    rt.click("Settings");
    frame(&mut rt);
    rt.click("set-sidebar-wide");
    frame(&mut rt);
    assert_eq!(rt.state.config.sidebar_width, SidebarWidth::Wide);
    assert_eq!(rt.state.config.sidebar_width.width(), 340.0);
    rt.click("set-sidebar-compact");
    frame(&mut rt);
    assert_eq!(rt.state.config.sidebar_width, SidebarWidth::Compact);
    assert_eq!(rt.state.config.sidebar_width.width(), 240.0);
    rt.click("Reset settings");
    frame(&mut rt);
    assert_eq!(rt.state.config.sidebar_width, SidebarWidth::Standard);
    assert_eq!(rt.state.config.sidebar_width.width(), 280.0);
}

#[test]
fn rich_blocks_parse_urls_inline_code_and_fences() {
    let blocks = parse_rich_blocks(
        "See https://example.com/docs. Run `cargo test`.\n```rust\nlet x = 1;\n```",
    );
    assert_eq!(blocks.len(), 2);
    assert_eq!(
        blocks[0],
        RichBlock::Paragraph(vec![
            InlineSpan::Plain("See ".into()),
            InlineSpan::Link("https://example.com/docs".into()),
            InlineSpan::Plain(". Run ".into()),
            InlineSpan::Code("cargo test".into()),
            InlineSpan::Plain(".".into()),
        ])
    );
    assert_eq!(blocks[1], RichBlock::CodeBlock("let x = 1;".into()));
}

#[test]
fn edit_delete_jump_latest_and_url_confirm() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, tx| {
        let snapshot = Snapshot {
            active: Some(1),
            detached: true,
            chats: vec![Chat {
                id: 1,
                title: "Chat 1".into(),
                can_send: true,
                ..Chat::default()
            }],
            messages: vec![Message {
                id: 21,
                sender: "You".into(),
                outgoing: true,
                text: "Original text".into(),
                ..Message::default()
            }],
            ..Snapshot::default()
        };
        s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
    });
    frame(&mut rt);
    // Jump to latest visible while detached.
    assert!(rt.find("jump-latest").is_some());
    rt.click("Jump to latest");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Latest(1)))
    ));
    // Select outgoing message -> Edit loads into composer -> Enter sends Request::Edit.
    rt.click("bubble-1-21");
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.draft.text = "unsent composer draft".into();
        }
    });
    frame(&mut rt);
    rt.click("edit-1-21");
    frame(&mut rt);
    assert!(rt.find("editing-banner").is_some());
    assert_eq!(rt.state.inbox().unwrap().draft.text, "Original text");
    rt.update(|s, tx| {
        if let Step::Ready(i) = &mut s.step {
            i.draft.text = "Edited text".into();
        }
        s.submit_message(1, tx);
    });
    frame(&mut rt);
    assert!(
        matches!(rx.try_recv(), Ok(Command::Messaging(Request::Edit { chat: 1, message: 21, text })) if text == "Edited text")
    );
    assert!(rt.find("editing-banner").is_none());
    assert_eq!(
        rt.state.inbox().unwrap().draft.text,
        "unsent composer draft"
    );
    // Delete shows inline confirm -> Confirm sends Request::Delete.
    rt.click("delete-1-21");
    frame(&mut rt);
    assert!(rt.find("delete-confirm").is_some());
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| { n.value() == Some("Delete this message for everyone?") })
    );
    rt.click("Delete message");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Delete {
            chat: 1,
            message: 21
        }))
    ));
    // URL confirm opens and Escape closes without launching browser.
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.confirm_url = Some("https://example.invalid/safe".into());
        }
    });
    frame(&mut rt);
    assert!(rt.find("url-confirm").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.find("url-confirm").is_none());
}

#[test]
fn editing_preserves_and_restores_composer_draft_on_cancel_and_reply() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    let _ = rx.try_recv();
    rt.update(|s, tx| {
        let Step::Ready(i) = &mut s.step else {
            panic!()
        };
        i.snapshot.active = Some(1);
        i.draft.text = "keep my draft".into();
        i.snapshot.messages = vec![
            Message {
                id: 21,
                outgoing: true,
                text: "Original".into(),
                ..Message::default()
            },
            Message {
                id: 22,
                outgoing: true,
                text: "Another message".into(),
                ..Message::default()
            },
        ];
        tx.focus("draft-1", true);
    });
    frame(&mut rt);
    rt.click("bubble-1-21");
    rt.click("edit-1-21");
    frame(&mut rt);
    assert_eq!(
        rt.state.inbox().unwrap().edit_draft.as_ref().unwrap().text,
        "keep my draft"
    );
    assert_eq!(rt.state.inbox().unwrap().draft.text, "Original");
    rt.click("bubble-1-22");
    rt.click("edit-1-22");
    frame(&mut rt);
    assert_eq!(
        rt.state.inbox().unwrap().edit_draft.as_ref().unwrap().text,
        "keep my draft"
    );
    assert_eq!(rt.state.inbox().unwrap().draft.text, "Another message");
    rt.click("Cancel edit");
    frame(&mut rt);
    assert_eq!(rt.state.inbox().unwrap().draft.text, "keep my draft");

    rt.update(|s, _| {
        let Step::Ready(i) = &mut s.step else {
            panic!()
        };
        i.edit_draft = Some(std::mem::take(&mut i.draft));
        i.editing_message = Some((1, 21));
        i.draft.text = "Edited version".into();
        Login::restore_edit_draft(i);
        i.replying_to = Some((
            1,
            ReplyInfo {
                message_id: 11,
                sender: "Sam".into(),
                snippet: "Hello".into(),
            },
        ));
    });
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().editing_message.is_none());
    assert_eq!(rt.state.inbox().unwrap().draft.text, "keep my draft");
    assert_eq!(
        rt.state
            .inbox()
            .unwrap()
            .replying_to
            .as_ref()
            .map(|r| r.1.message_id),
        Some(11)
    );
    rt.update(|s, tx| {
        let Step::Ready(i) = &mut s.step else {
            panic!()
        };
        i.replying_to = None;
        i.draft.text = "chat one draft".into();
        i.edit_draft = Some(std::mem::take(&mut i.draft));
        i.editing_message = Some((1, 21));
        i.draft.text = "edited text".into();
        s.select(Some(2), tx);
    });
    frame(&mut rt);
    assert_eq!(rt.state.inbox().unwrap().drafts[&1].text, "chat one draft");
}

#[test]
fn info_panel_shared_files_and_drop_files() {
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("telerush-drop-{}", getrandom::u64().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let file_path = dir.join("dropped.txt");
    std::fs::write(&file_path, "Dropped sample").unwrap();

    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    event(&mut rt, Some(1));
    // Info drawer opens, shows shared file, and closes back to Info button.
    rt.click("Info");
    frame(&mut rt);
    assert!(rt.find("info-panel").is_some());
    assert!(rt.find("info-dl-1-11").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.find("info-panel").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Info"))
    );
    // Drop file validates and opens confirmation banner (never auto-sends).
    rt.update(|s, tx| s.drop_files(1, &[file_path], tx));
    frame(&mut rt);
    assert!(rt.find("confirm").is_some());
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn transfer_failed_saved_and_shared_file_retry_ui() {
    for size in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, rx) = ready(false, size);
        rt.click("chat-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| {
            let snapshot = Snapshot {
                active: Some(1),
                chats: vec![Chat {
                    id: 1,
                    title: "Chat 1".into(),
                    can_send: true,
                    ..Chat::default()
                }],
                messages: vec![
                    Message {
                        id: 31,
                        sender: "Sam".into(),
                        attachment: Some(Attachment {
                            label: "Document".into(),
                            file_name: Some("failed.txt".into()),
                            mime_type: Some("text/plain".into()),
                            dimensions: None,
                            file_id: 31,
                            size: 42,
                            status: Transfer::Failed,
                            progress: None,
                            saved_path: None,
                            local_path: None,
                        }),
                        ..Message::default()
                    },
                    Message {
                        id: 32,
                        sender: "Sam".into(),
                        attachment: Some(Attachment {
                            label: "Document".into(),
                            file_name: Some("saved.txt".into()),
                            mime_type: Some("text/plain".into()),
                            dimensions: None,
                            file_id: 32,
                            size: 42,
                            status: Transfer::Saved,
                            progress: None,
                            saved_path: None,
                            local_path: None,
                        }),
                        ..Message::default()
                    },
                ],
                ..Snapshot::default()
            };
            s.receive_with_focus(Event::Inbox(Box::new(snapshot)), tx);
        });
        frame(&mut rt);

        assert!(rt.find("transfer").is_some());
        assert!(rt.find("retry-download").is_some());
        rt.click("retry-download");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Download {
                chat: 1,
                message: 31
            }))
        ));
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));

        assert!(rt.find("view-1-32").is_some());
        rt.click("Info");
        frame(&mut rt);
        assert!(rt.find("info-panel").is_some());
        assert!(rt.find("shared-file-retry").is_some());
        rt.click("shared-file-retry");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Download {
                chat: 1,
                message: 31
            }))
        ));
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    }
}

#[test]
fn diagnostics_panel_opens_refreshes_and_closes_on_escape() {
    for size in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, _rx) = ready(false, size);
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.diagnostics.set_system_info(diagnostics::SystemInfo {
                    cores: 8,
                    total_ram_bytes: Some(16 * 1024 * 1024 * 1024),
                    disk_used_bytes: Some(200 * 1024 * 1024 * 1024),
                    disk_total_bytes: Some(500 * 1024 * 1024 * 1024),
                });
                i.diagnostics.record_sample(diagnostics::Sample {
                    cpu_pct: 4.5,
                    rss_kib: 64 * 1024,
                    footprint_bytes: Some(50 * 1024 * 1024),
                });
                i.diagnostics.record_sample(diagnostics::Sample {
                    cpu_pct: 8.2,
                    rss_kib: 72 * 1024,
                    footprint_bytes: Some(58 * 1024 * 1024),
                });
            }
        });
        rt.click("Diagnostics");
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().diagnostics_open);
        assert!(rt.find("diagnostics-pane").is_some());
        assert!(rt.find("diag-cpu-card").is_some());
        assert!(rt.find("diag-mem-card").is_some());
        assert!(rt.find("diag-disk-card").is_some());
        assert!(rt.find("diag-table").is_some());
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Physical footprint"))
        );
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Resident (RSS)"))
        );
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Live (2s)"))
        );
        rt.click("Toggle diagnostics live");
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().diagnostics_paused);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Paused"))
        );
        rt.click("Toggle diagnostics live");
        frame(&mut rt);
        assert!(!rt.state.inbox().unwrap().diagnostics_paused);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Live (2s)"))
        );
        rt.click("Refresh diagnostics");
        frame(&mut rt);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Diagnostics updated."))
        );
        key(&mut rt, Key::Escape);
        assert!(!rt.state.inbox().unwrap().diagnostics_open);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(id, node)| {
            *id == tree.focus && node.label() == Some("Resources and Diagnostics")
        }));
        // Cmd+Shift+D toggles Diagnostics open and closed.
        let mut shortcut = KeyEvent::from(Key::Text("D".into()));
        shortcut.mods.cmd = true;
        shortcut.mods.shift = true;
        rt.update(|s, tx| assert!(s.on_key(&shortcut, tx)));
        frame(&mut rt);
        assert!(rt.state.inbox().unwrap().diagnostics_open);
        rt.update(|s, tx| assert!(s.on_key(&shortcut, tx)));
        frame(&mut rt);
        assert!(!rt.state.inbox().unwrap().diagnostics_open);
    }
}

#[test]
fn folder_rail_shortcuts_and_alt_chat_step() {
    for size in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, rx) = ready(false, size);
        assert!(rt.find("folder-rail").is_some());
        assert!(rt.find("summary-count").is_some());
        // Cmd+1..5 switches folders.
        for (digit, expected) in [
            ("2", Folder::Unread),
            ("3", Folder::Pinned),
            ("4", Folder::Drafts),
            ("5", Folder::Muted),
            ("1", Folder::All),
        ] {
            let mut ev = KeyEvent::from(Key::Text(digit.into()));
            ev.mods.cmd = true;
            rt.update(|s, tx| assert!(s.on_key(&ev, tx)));
            frame(&mut rt);
            assert_eq!(rt.state.inbox().unwrap().folder, expected);
        }
        // Alt+Down opens first chat, Alt+Down steps to second, Alt+Up returns to first.
        let mut alt_down = KeyEvent::from(Key::Down);
        alt_down.mods.alt = true;
        let mut alt_up = KeyEvent::from(Key::Up);
        alt_up.mods.alt = true;
        rt.update(|s, tx| assert!(s.on_key(&alt_down, tx)));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
        rt.update(|s, tx| assert!(s.on_key(&alt_down, tx)));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(2)))
        ));
        rt.update(|s, tx| assert!(s.on_key(&alt_up, tx)));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(1)))
        ));
    }
}

#[test]
fn bubbles_wrap_long_text_and_inline_links_within_max_width() {
    for (width, height) in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, _rx) = ready(false, (width, height));
        rt.click("chat-1");
        event(&mut rt, Some(1));
        rt.update(|s, _| {
            let Step::Ready(i) = &mut s.step else {
                panic!("expected ready inbox");
            };
            i.snapshot.messages = vec![
                Message {
                    id: 101,
                    topic_id: None,
                    sender: "Test participant".into(),
                    outgoing: false,
                    text: "Agent butuh public key dari hub. Konfigurasi di /etc/beszel-agent.conf (EnvironmentFile). Isi file tersebut perlu KEY atau KEY_FILE + HUB_URL (jika hub remote).".into(),
                    entities: Vec::new(),
                    reply_to: None,
                    reactions: Vec::new(),
                    rich_media: None,
                    pending: false,
                    failed: false,
                    retry_allowed: false,
                    attachment: None,
                    date: 0,
                    edited: false,
                    read: false,
                },
                Message {
                    id: 102,
                    topic_id: None,
                    sender: "Test participant".into(),
                    outgoing: false,
                    text: "• Hub URL (misal http://hub-ip:8090)\nhttps://example.invalid/"
                        .to_owned()
                        .chars()
                        .chain("very-long-segment-".repeat(8).chars())
                        .collect::<String>()
                        .into(),
                    entities: Vec::new(),
                    reply_to: None,
                    reactions: Vec::new(),
                    rich_media: None,
                    pending: false,
                    failed: false,
                    retry_allowed: false,
                    attachment: None,
                    date: 0,
                    edited: false,
                    read: false,
                },
                Message {
                    id: 103,
                    topic_id: None,
                    sender: "You".into(),
                    outgoing: true,
                    text: "Hi".into(),
                    entities: Vec::new(),
                    reply_to: None,
                    reactions: Vec::new(),
                    rich_media: None,
                    pending: false,
                    failed: false,
                    retry_allowed: false,
                    attachment: None,
                    date: 0,
                    edited: false,
                    read: true,
                },
            ];
        });
        frame(&mut rt);

        let max_expected = if width >= 720.0 { 560.0 + 0.5 } else { width };
        for id in [101, 102] {
            let (bubble, _) = rt
                .presented(&format!("bubble-1-{id}"))
                .unwrap_or_else(|| panic!("missing bubble-1-{id} at {width}x{height}"));
            let (body, _) = rt
                .presented(&format!("bubble-1-{id}/body"))
                .unwrap_or_else(|| panic!("missing body for bubble-1-{id} at {width}x{height}"));
            assert!(
                bubble[2] <= max_expected,
                "bubble-1-{id} width {} exceeded {} at {width}x{height}",
                bubble[2],
                max_expected
            );
            assert!(
                body[0] + body[2] <= bubble[0] + bubble[2] + 0.5,
                "bubble-1-{id} body right edge {} exceeded bubble right edge {} at {width}x{height}",
                body[0] + body[2],
                bubble[0] + bubble[2]
            );
            assert!(
                body[3] > 30.0,
                "bubble-1-{id} body height {} did not wrap at {width}x{height}",
                body[3]
            );
        }

        let (short_bubble, _) = rt
            .presented("bubble-1-103")
            .expect("missing short outgoing bubble");
        assert!(
            short_bubble[2] < 200.0,
            "short bubble stretched to {} at {width}x{height}",
            short_bubble[2]
        );

        // Clicking the inline URL opens the confirmation view.
        rt.click("http://hub-ip:8090");
        frame(&mut rt);
        assert_eq!(
            rt.state.inbox().unwrap().confirm_url.as_deref(),
            Some("http://hub-ip:8090")
        );
        let (confirm_val, _) = rt
            .presented("url-confirm-value")
            .expect("missing url-confirm-value");
        assert!(
            confirm_val[0] + confirm_val[2] <= width + 0.5,
            "url-confirm-value right edge {} exceeded viewport width {width}",
            confirm_val[0] + confirm_val[2]
        );

        // An unbroken long URL in url-confirm also wraps within the viewport.
        let long_url = format!("https://example.invalid/{}", "long-token-".repeat(12));
        rt.update(move |s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.confirm_url = Some(long_url.clone());
            }
        });
        frame(&mut rt);
        let (confirm_long, _) = rt
            .presented("url-confirm-value")
            .expect("missing long url-confirm-value");
        assert!(
            confirm_long[0] + confirm_long[2] <= width + 0.5,
            "long url-confirm-value right edge {} exceeded viewport width {width}",
            confirm_long[0] + confirm_long[2]
        );
    }
}

#[test]
fn versions_change_on_inplace_message_and_chat_updates() {
    let (mut rt, _rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));

    let inbox = rt.state.inbox().unwrap();
    let m_before = messages_version(&inbox.snapshot.messages);
    let c_before = chats_version(inbox, &[0]);

    rt.update(|s, _| {
        let Step::Ready(i) = &mut s.step else {
            panic!("expected ready inbox");
        };
        i.snapshot.messages[0].text = "Edited body text".into();
        i.snapshot.messages[0].edited = true;
        i.snapshot.messages[0].read = true;
        i.snapshot.chats[0].preview = "Edited body text".into();
    });
    frame(&mut rt);

    let inbox = rt.state.inbox().unwrap();
    assert_ne!(m_before, messages_version(&inbox.snapshot.messages));
    assert_ne!(c_before, chats_version(inbox, &[0]));
}

#[test]
fn community_forum_topics_navigation_draft_isolation_and_readonly_channel() {
    for (width, height) in [(1000.0, 700.0), (480.0, 640.0)] {
        let (mut rt, rx) = ready(false, (width, height));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.chats = vec![
                    Chat {
                        id: 10,
                        title: "TeleRush Community".into(),
                        kind: ChatKind::Forum,
                        is_forum: true,
                        member_count: 140,
                        can_send: true,
                        ..Default::default()
                    },
                    Chat {
                        id: 20,
                        title: "TeleRush Broadcast".into(),
                        kind: ChatKind::Channel,
                        member_count: 500,
                        can_send: false,
                        ..Default::default()
                    },
                ];
            }
        });
        frame(&mut rt);

        // Open community -> shows topics list.
        rt.click("chat-10");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::Open(10)))
        ));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.active = Some(10);
                i.snapshot.topics = vec![
                    ForumTopic {
                        thread_id: 1,
                        name: "General".into(),
                        is_general: true,
                        unread: 2,
                        preview: "Welcome".into(),
                        ..Default::default()
                    },
                    ForumTopic {
                        thread_id: 2,
                        name: "Design".into(),
                        preview: "Spacing".into(),
                        ..Default::default()
                    },
                    ForumTopic {
                        thread_id: 3,
                        name: "Rules".into(),
                        closed: true,
                        preview: "Read only".into(),
                        ..Default::default()
                    },
                ];
            }
        });
        frame(&mut rt);
        assert!(rt.find("topics-list").is_some());
        assert!(rt.find("topic-10-1").is_some());

        // Open topic 1, type draft, return to topics, open topic 2 -> draft isolated.
        rt.click("topic-10-1");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::OpenTopic {
                chat: 10,
                thread_id: 1
            }))
        ));
        frame(&mut rt);
        assert!(rt.find("topic-header").is_some());
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.draft.text = "Draft in General".into();
            }
        });
        rt.click("back-to-topics");
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Messaging(Request::CloseTopic(10)))
        ));
        frame(&mut rt);
        assert!(rt.find("topics-list").is_some());
        assert_eq!(
            rt.state.inbox().unwrap().topic_drafts[&(10, 1)].text,
            "Draft in General"
        );

        // Closed topic shows read-only notice.
        rt.click("topic-10-3");
        frame(&mut rt);
        assert!(rt.find("read-only").is_some());
        assert!(rt.find("Send").is_none());

        // Channel shows read-only banner.
        rt.update(|s, tx| s.select(Some(20), tx));
        rt.update(|s, _| {
            if let Step::Ready(i) = &mut s.step {
                i.snapshot.active = Some(20);
                i.snapshot.active_topic = None;
            }
        });
        frame(&mut rt);
        assert!(rt.find("read-only").is_some());
        assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    }
}

#[test]
fn community_topic_search_create_context_menu_and_all_messages_badge() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.chats = vec![Chat {
                id: 10,
                title: "TeleRush Community".into(),
                kind: ChatKind::Forum,
                is_forum: true,
                member_count: 140,
                can_send: true,
                can_create_topics: true,
                ..Default::default()
            }];
            i.selected = Some(10);
            i.snapshot.active = Some(10);
            i.snapshot.topics = vec![
                ForumTopic {
                    thread_id: 1,
                    name: "General".into(),
                    is_general: true,
                    preview: "Welcome".into(),
                    ..Default::default()
                },
                ForumTopic {
                    thread_id: 2,
                    name: "Design".into(),
                    preview: "Spacing".into(),
                    ..Default::default()
                },
            ];
        }
    });
    frame(&mut rt);

    // Search topics filters locally.
    assert!(rt.find("topic-search").is_some());
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.topic_search.text = "des".into();
        }
    });
    frame(&mut rt);
    assert!(rt.find("topic-10-1").is_none());
    assert!(rt.find("topic-10-2").is_some());

    // Clear topic search restores all topics.
    rt.click("Clear topic search");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SearchTopics { chat: 10, query })) if query.is_empty()
    ));
    frame(&mut rt);
    assert!(rt.find("topic-10-1").is_some());

    // New topic inline bar submits Request::CreateTopic.
    rt.click("new-topic-btn");
    frame(&mut rt);
    assert!(rt.find("new-topic-input").is_some());
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.new_topic_name.text = "Releases".into();
        }
    });
    frame(&mut rt);
    rt.click("create-topic-submit");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::CreateTopic { chat: 10, name })) if name == "Releases"
    ));

    // Topic row context menu pins topic.
    frame(&mut rt);
    let (x, y) = rt.find("topic-10-2").expect("missing topic-10-2");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(Some("pin")).unwrap();
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::ToggleTopicPinned {
            chat: 10,
            thread_id: 2,
            pinned: true
        }))
    ));

    // All messages view shows clickable topic badge on messages.
    rt.click("all-messages");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::OpenAllMessages(10)))
    ));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.messages = vec![Message {
                id: 50,
                topic_id: Some(2),
                sender: "Alice".into(),
                text: "Check spacing".into(),
                ..Default::default()
            }];
        }
    });
    frame(&mut rt);
    assert!(rt.find("msg-topic-50-2").is_some());
    rt.click("msg-topic-50-2");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::OpenTopic {
            chat: 10,
            thread_id: 2
        }))
    ));
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn sidebar_chat_right_click_context_menu() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    let (x, y) = rt.find("chat-1").expect("missing chat-1");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(Some("pin")).unwrap();
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().pinned.contains(&1));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SetPinned {
            chat: 1,
            pinned: true
        }))
    ));

    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("mute")).unwrap();
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().snapshot.chats[0].muted);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SetMuted {
            chat: 1,
            muted: true
        }))
    ));

    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("unread")).unwrap();
    frame(&mut rt);
    assert_eq!(rt.state.inbox().unwrap().snapshot.chats[0].unread, 0);
    assert!(!rt.state.inbox().unwrap().snapshot.chats[0].marked_unread);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SetUnread {
            chat: 1,
            unread: false
        }))
    ));

    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("unread")).unwrap();
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().snapshot.chats[0].marked_unread);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SetUnread {
            chat: 1,
            unread: true
        }))
    ));

    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            let mut d = TextEdit::default();
            d.text = "Temp draft".into();
            i.drafts.insert(1, d);
        }
    });
    frame(&mut rt);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(Some("clear-draft")).unwrap();
    frame(&mut rt);
    assert!(!rt.state.inbox().unwrap().has_draft(1));

    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("info")).unwrap();
    frame(&mut rt);
    assert!(rt.state.inbox().unwrap().info_open);
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn live_inbox_reply_quote_and_cancel_flow() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));
    frame(&mut rt);

    rt.click("bubble-1-11");
    frame(&mut rt);
    rt.click("reply-1-11");
    frame(&mut rt);
    assert!(rt.find("replying-banner").is_some());
    rt.click("cancel-reply");
    frame(&mut rt);
    assert!(rt.find("replying-banner").is_none());

    rt.click("bubble-1-11");
    frame(&mut rt);
    rt.click("reply-1-11");
    frame(&mut rt);
    rt.update(|s, tx| {
        if let Step::Ready(i) = &mut s.step {
            i.draft.text = "Replying here".into();
        }
        s.submit_message(1, tx);
    });
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Reply {
            chat: 1,
            reply_to: 11,
            ref text
        })) if text == "Replying here"
    ));
    assert!(rt.state.inbox().unwrap().replying_to.is_none());
}

#[test]
fn bubble_right_click_context_menu() {
    let (mut rt, _rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));
    frame(&mut rt);

    let (x, y) = rt.find("bubble-1-11").expect("missing bubble-1-11");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(Some("reply")).unwrap();
    frame(&mut rt);
    assert!(rt.find("replying-banner").is_some());
    assert_eq!(
        rt.state
            .inbox()
            .unwrap()
            .replying_to
            .as_ref()
            .map(|(_, r)| r.message_id),
        Some(11)
    );
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn photo_thumbnail_and_image_viewer_render_safely() {
    let dir = std::env::temp_dir().join(format!("telerush-img-test-{}", getrandom::u64().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let bmp_path = dir.join("tiny.bmp");
    let mut bmp = vec![0u8; 54 + 8];
    let bmp_len = bmp.len() as u32;
    bmp[0..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&bmp_len.to_le_bytes());
    bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&2i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
    bmp[54..57].copy_from_slice(&[0, 128, 0]);
    bmp[57..60].copy_from_slice(&[0, 128, 255]);
    std::fs::write(&bmp_path, &bmp).unwrap();
    let bmp_path = std::fs::canonicalize(&bmp_path).unwrap();

    let (mut rt, _rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));
    let path_clone = bmp_path.clone();
    let path_for_thumb = bmp_path.clone();
    rt.update(move |s, _| {
        if let Step::Ready(i) = &mut s.step {
            if let Some((w, h, rgba)) = load_image_preview(&path_for_thumb, 320) {
                i.thumbnails.insert(
                    path_for_thumb.clone(),
                    (w, h, Pixels::from_rgba(w, h, rgba)),
                );
            }
            i.snapshot.messages[0].attachment = Some(Attachment {
                label: "Photo".into(),
                file_name: Some("tiny.bmp".into()),
                mime_type: Some("image/bmp".into()),
                dimensions: Some((2, 1)),
                file_id: 99,
                size: bmp.len() as u64,
                status: Transfer::Saved,
                progress: None,
                saved_path: Some(path_clone.clone()),
                local_path: Some(path_clone),
            });
        }
    });
    frame(&mut rt);
    assert!(rt.find("photo-thumb").is_some());
    rt.click("photo-thumb");
    frame(&mut rt);
    assert!(rt.find("viewer-image").is_some());
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pinned_message_banner_renders_in_conversation() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.pinned_message = Some(telerush_rune::messaging::PinnedMessage {
                message_id: 99,
                sender: "Sam".into(),
                snippet: "Meeting at 3pm".into(),
            });
        }
    });
    frame(&mut rt);
    assert!(rt.find("pinned-banner").is_some());
    rt.click("pinned-banner");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::JumpToMessage {
            chat: 1,
            message_id: 99
        }))
    ));
    assert_eq!(rt.state.inbox().unwrap().highlighted_message, Some(99));
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn forward_message_picker_dispatches_and_closes() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.chats.push(Chat {
                id: 2,
                title: "Target Chat".into(),
                can_send: true,
                ..Default::default()
            });
        }
    });
    rt.click("chat-1");
    event(&mut rt, Some(1));
    frame(&mut rt);
    let (x, y) = rt.find("bubble-1-11").expect("missing bubble-1-11");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("forward")).unwrap();
    frame(&mut rt);
    assert!(rt.find("forward-picker").is_some());
    rt.click("forward-to-2");
    frame(&mut rt);
    assert!(rt.find("forward-picker").is_none());
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Forward {
            from_chat: 1,
            message_id: 11,
            to_chat: 2
        }))
    ));
}

#[test]
fn message_reactions_render_and_toggle_from_context_menu() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.messages[0]
                .reactions
                .push(telerush_rune::messaging::Reaction {
                    emoji: "👍".into(),
                    count: 2,
                    chosen: false,
                });
        }
    });
    frame(&mut rt);
    assert!(rt.find("reactions-row").is_some());
    let (x, y) = rt.find("bubble-1-11").expect("missing bubble-1-11");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("react:👍")).unwrap();
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::ToggleReaction {
            chat: 1,
            message_id: 11,
            ref emoji,
            add: true
        })) if emoji == "👍"
    ));
}

#[test]
fn global_message_search_toggles_and_opens_hit_chat() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("global-search-toggle");
    frame(&mut rt);
    assert!(rt.find("global-search-results").is_some());
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.search.text = "needle".into();
            i.snapshot.global_search_results = vec![telerush_rune::messaging::SearchHit {
                chat_id: 1,
                chat_title: "Sample".into(),
                message_id: 42,
                sender: "Sam".into(),
                snippet: "Found needle".into(),
                date: 0,
            }];
        }
    });
    frame(&mut rt);
    rt.click("gsearch-1-42");
    frame(&mut rt);
    assert!(rt.find("global-search-results").is_none());
    assert_eq!(rt.state.inbox().unwrap().selected, Some(1));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::JumpToMessage {
            chat: 1,
            message_id: 42
        }))
    ));
    assert_eq!(rt.state.inbox().unwrap().highlighted_message, Some(42));
}

#[test]
fn rich_media_cards_render_in_bubbles() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("chat-1");
    event(&mut rt, Some(1));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.messages[0].rich_media = Some(RichMedia::Poll {
                question: "Best toolkit?".into(),
                options: vec![("Rune".into(), 5, 100)],
                chosen_options: Vec::new(),
                allows_multiple: false,
                total_voters: 5,
                is_closed: false,
            });
        }
    });
    frame(&mut rt);
    assert!(rt.find("rich-media").is_some());
    rt.click("poll-opt-1-11-0");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::VotePoll {
            chat: 1,
            message_id: 11,
            ref option_ids
        })) if option_ids == &[0]
    ));
    let (x, y) = rt.find("bubble-1-11").expect("bubble-1-11");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("pin-msg")).unwrap();
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::PinMessage {
            chat: 1,
            message_id: 11,
            pin: true
        }))
    ));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.messages[0].text = "bold link".into();
            i.snapshot.messages[0].entities = vec![
                TextEntity {
                    offset: 0,
                    length: 4,
                    kind: EntityKind::Bold,
                },
                TextEntity {
                    offset: 5,
                    length: 4,
                    kind: EntityKind::TextUrl("https://example.com".into()),
                },
            ];
        }
    });
    frame(&mut rt);
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn connection_banner_and_private_online_status_render() {
    let (mut rt, _rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.connection = ConnectionState::WaitingForNetwork;
            i.snapshot.chats[0].online = true;
            i.snapshot.chats[0].status = "Online".into();
        }
    });
    frame(&mut rt);
    assert!(rt.find("connection-banner").is_some());
    assert!(rt.find("online-dot").is_some());
    rt.click("chat-1");
    event(&mut rt, Some(1));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.chats[0].online = true;
            i.snapshot.chats[0].status = "Online".into();
        }
    });
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Online"))
    );
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn new_chat_panel_and_join_leave_actions() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.click("new-chat-btn");
    frame(&mut rt);
    assert!(rt.find("new-chat-panel").is_some());
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.contact_results = vec![ContactHit {
                chat_id: 0,
                user_id: 77,
                title: "Alice".into(),
                username: "alice".into(),
                is_channel: false,
            }];
        }
    });
    frame(&mut rt);
    rt.click("contact-hit-0-77");
    frame(&mut rt);
    assert!(rt.find("new-chat-panel").is_none());
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::ClearContactSearch))
    ));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::OpenUser(77)))
    ));

    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.chats[0].kind = ChatKind::Group;
            i.snapshot.chats[0].not_joined = true;
        }
    });
    rt.click("chat-1");
    event(&mut rt, Some(1));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.chats[0].kind = ChatKind::Group;
            i.snapshot.chats[0].not_joined = true;
        }
    });
    frame(&mut rt);
    rt.click("join-chat-btn");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::JoinChat(1)))
    ));

    rt.click("Info");
    frame(&mut rt);
    rt.click("leave-chat-btn");
    frame(&mut rt);
    rt.click("confirm-leave-btn");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Close))
    ));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::LeaveChat(1)))
    ));
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn archived_folder_archive_action_saved_messages_and_server_draft() {
    let (mut rt, rx) = ready(false, (1000.0, 700.0));
    rt.update(|s, _| {
        if let Step::Ready(i) = &mut s.step {
            i.snapshot.chats.push(Chat {
                id: 99,
                title: "Archived Chat".into(),
                archived: true,
                can_send: true,
                ..Default::default()
            });
            i.snapshot.chats[0].server_draft = Some("Resume draft".into());
        }
    });
    frame(&mut rt);
    // Archived chat is hidden from All.
    assert!(rt.find("chat-99").is_none());
    // Switch to Archived folder triggers LoadArchive and shows chat-99.
    rt.click("Filter archived");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::LoadArchive))
    ));
    assert!(rt.find("chat-99").is_some());
    // Back to All, selecting chat-1 prefills server_draft.
    rt.click("Filter all");
    frame(&mut rt);
    rt.click("chat-1");
    event(&mut rt, Some(1));
    assert_eq!(rt.state.inbox().unwrap().draft.text, "Resume draft");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::Open(1)))
    ));
    // Context menu Archive emits SetArchived.
    let (x, y) = rt.find("chat-1").expect("chat-1");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("archive")).unwrap();
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::SetArchived {
            chat: 1,
            archived: true
        }))
    ));
    // Saved Messages shortcut in Account menu.
    rt.click("Account");
    frame(&mut rt);
    rt.click("saved-messages-btn");
    frame(&mut rt);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Messaging(Request::OpenSavedMessages))
    ));
}
