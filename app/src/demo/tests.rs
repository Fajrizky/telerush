use super::fixtures::*;
use super::state::*;
use super::view::view;
use crate::login_mode;
use crate::ui::filters::{Folder, SortOrder};
use crate::ui::format::initials;
use crate::ui::rich_text::{RichBlock, parse_rich_blocks};
use rune::{Key, KeyEvent};
use telerush_fixtures::{CHAT_COUNT, MESSAGES_PER_CHAT as HISTORY};
use telerush_rune::diagnostics::{self};
use telerush_rune::settings::{Appearance, Density, SendShortcut, SidebarWidth, TextScale};

use rune::{Env, Runtime};

fn frame(rt: &mut Runtime<State>) {
    rt.frame(0.016);
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

fn key(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent::from(key));
    frame(rt);
}

fn demo(dark: bool, size: (f32, f32), empty: bool) -> Runtime<State> {
    let mut state = State::default();
    state.empty = empty;
    let mut rt = Runtime::new(state, view, size, Env::new(dark, 2.0));
    rt.enable_key_warnings();
    frame(&mut rt);
    rt
}

#[test]
fn login_is_exclusive() {
    assert_eq!(login_mode(std::iter::empty::<&str>()), Ok(true));
    assert_eq!(login_mode(["-psn_0_12345"].into_iter()), Ok(true));
    assert_eq!(login_mode(["--login"].into_iter()), Ok(true));
    assert_eq!(login_mode(["--demo"].into_iter()), Ok(false));
    assert_eq!(login_mode(["--empty"].into_iter()), Ok(false));
    assert_eq!(login_mode(["--tdlib-check"].into_iter()), Ok(false));
    assert_eq!(login_mode(["--empty", "--tdlib"].into_iter()), Ok(false));
    assert_eq!(login_mode(["--demo", "--tdlib"].into_iter()), Ok(false));
    for arg in [
        "--demo",
        "--empty",
        "--tdlib",
        "--tdlib-check",
        "--tree",
        "--snap",
        "--login",
    ] {
        assert!(login_mode([arg, "--login"].into_iter()).is_err());
        assert!(login_mode(["--login", arg].into_iter()).is_err());
    }
}

#[test]
fn empty_benchmark_stays_blank() {
    let rt = demo(false, (1000.0, 700.0), true);
    assert!(rt.find("sidebar").is_none());
    assert!(rt.find("conversation").is_none());
    assert!(rt.find("demo-notice").is_none());
}

#[test]
fn wide_and_narrow_layouts_isolate_drafts_and_send() {
    for dark in [false, true] {
        let mut rt = demo(dark, (1000.0, 700.0), false);
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("conversation").is_some());
        assert!(rt.find("Chats").is_none());

        rt.click("draft-0");
        key(&mut rt, Key::Text("Draft zero".into()));
        assert_eq!(rt.state.draft.text, "Draft zero");

        // Resize below 720 pt preserves draft and reveals Chats button.
        rt.set_viewport((480.0, 640.0), 2.0);
        frame(&mut rt);
        assert!(rt.find("sidebar").is_none());
        assert!(rt.find("Chats").is_some());
        assert_eq!(rt.state.draft.text, "Draft zero");

        // Return to list, switch to chat 1, verify isolated draft.
        rt.click("Chats");
        frame(&mut rt);
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("conversation").is_none());

        rt.click("chat-1");
        frame(&mut rt);
        assert_eq!(rt.state.selected, Some(1));
        assert!(rt.state.draft.text.is_empty());
        assert_eq!(rt.state.drafts[&0].text, "Draft zero");

        // Multi-line draft with Shift+Return and send via Return.
        key(&mut rt, Key::Text("Line 1".into()));
        let mut newline = KeyEvent::from(Key::Enter);
        newline.mods.shift = true;
        rt.key(newline);
        frame(&mut rt);
        key(&mut rt, Key::Text("Line 2".into()));
        assert_eq!(rt.state.draft.text, "Line 1\nLine 2");

        // IME preedit must block submit.
        rt.update(|s, tx| {
            s.draft.ime(&rune::Ime::Preedit("文".into(), None, vec![]));
            s.send(tx);
        });
        frame(&mut rt);
        assert!(!rt.state.sent.contains_key(&1));

        // Clear preedit and send once.
        rt.update(|s, tx| {
            s.draft
                .ime(&rune::Ime::Preedit(String::new(), None, vec![]));
            s.send(tx);
        });
        frame(&mut rt);
        assert_eq!(rt.state.sent[&1][0].text, "Line 1\nLine 2");
        assert!(rt.state.draft.text.is_empty());
    }
}

#[test]
fn paging_and_appearance_preserve_state() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    rt.click("draft-0");
    key(&mut rt, Key::Text("Keep me".into()));

    rt.click("Older");
    frame(&mut rt);
    assert_eq!(rt.state.page, 1);

    // Open appearance disclosure, switch to Dark, then Escape closes and restores focus.
    rt.click("Appearance");
    frame(&mut rt);
    assert!(rt.find("appearance-Dark").is_some());
    rt.click("appearance-Dark");
    frame(&mut rt);
    assert_eq!(rt.state.appearance, Appearance::Dark);
    assert!(!rt.state.appearance_open);
    assert_eq!(rt.state.page, 1);
    assert_eq!(rt.state.draft.text, "Keep me");

    rt.click("Appearance");
    frame(&mut rt);
    key(&mut rt, Key::Escape);
    assert!(!rt.state.appearance_open);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Appearance, Dark"))
    );

    rt.click("Newer");
    frame(&mut rt);
    assert_eq!(rt.state.page, 0);
    rt.click("Older");
    frame(&mut rt);
    rt.click("Latest");
    frame(&mut rt);
    assert_eq!(rt.state.page, 0);
}

#[test]
fn enlarged_text_stacks_composer_actions_below_input() {
    let mut rt = demo(true, (420.0, 480.0), false);
    rt.set_system_text_scale(1.5);
    frame(&mut rt);
    rt.settle_all();
    frame(&mut rt);
    let (_, input_y) = rt.find("input").unwrap();
    let (send_x, send_y) = rt.find("Send").unwrap();
    assert!((0.0..420.0).contains(&send_x));
    assert!((input_y..480.0).contains(&send_y));
}

#[test]
fn no_selection_shows_prompt_and_demo_notice() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    rt.update(|s, _| s.selected = None);
    frame(&mut rt);
    assert!(rt.find("choose").is_some());
    assert!(rt.find("demo-notice").is_some());
}

#[test]
fn chat_search_filters_navigates_clears_and_preserves_drafts() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    // Save a draft and a sent message in chat 0 so preview search can match it.
    rt.click("draft-0");
    key(&mut rt, Key::Text("unique-local-marker".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.sent[&0][0].text, "unique-local-marker");
    key(&mut rt, Key::Text("Draft in zero".into()));

    // Initially no Clear button when search is empty.
    assert!(rt.find("Clear search").is_none());

    // Filter by local sent message preview (case-insensitive, trimmed).
    rt.click("search-chats");
    key(&mut rt, Key::Text("  UNIQUE-LOCAL-MARKER ".into()));
    assert!(rt.find("Clear search").is_some());
    assert!(rt.find("chat-0").is_some());
    assert!(rt.find("chat-1").is_none());

    // Empty match state.
    rt.click("Clear search");
    frame(&mut rt);
    assert!(rt.state.search.text.is_empty());
    assert!(rt.find("Clear search").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
    );

    rt.click("search-chats");
    key(&mut rt, Key::Text("zzzz-no-match-9999".into()));
    assert!(rt.find("no-matching-chats").is_some());

    // Escape clears non-empty query and keeps focus on search-chats.
    key(&mut rt, Key::Escape);
    assert!(rt.state.search.text.is_empty());
    assert!(rt.find("no-matching-chats").is_none());
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
    );

    // Filter by title: "chat 42" matches 42, 420..=429.
    rt.click("search-chats");
    key(&mut rt, Key::Text("chat 42".into()));
    assert!(rt.find("chat-42").is_some());
    assert!(rt.find("chat-420").is_some());
    assert!(rt.find("chat-0").is_none());

    // Arrow Down from search focuses first filtered match (chat-42).
    key(&mut rt, Key::Down);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes.iter().any(|(id, node)| *id == tree.focus
            && node.label().is_some_and(|l| l.starts_with("Chat 42,")))
    );

    // Arrow Down steps through filtered list (chat-420), Up returns to chat-42, Up again returns to search.
    key(&mut rt, Key::Down);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes.iter().any(|(id, node)| *id == tree.focus
            && node.label().is_some_and(|l| l.starts_with("Chat 420,")))
    );
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Search chats"))
    );

    // Return in search opens first match while preserving draft in chat 0.
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.selected, Some(42));
    assert!(rt.state.draft.text.is_empty());
    assert_eq!(rt.state.drafts[&0].text, "Draft in zero");
}

#[test]
fn narrow_search_ime_blocks_submit() {
    let mut rt = demo(true, (480.0, 640.0), false);
    rt.click("Chats");
    frame(&mut rt);
    rt.click("search-chats");
    key(&mut rt, Key::Text("chat 7".into()));
    rt.update(|s, _| {
        s.search.ime(&rune::Ime::Preedit("文".into(), None, vec![]));
    });
    key(&mut rt, Key::Enter);
    assert!(rt.state.selected.is_none());
}

fn cmd_key(key: &str) -> KeyEvent {
    let mut ev = KeyEvent::from(Key::Text(key.into()));
    ev.mods.cmd = true;
    ev
}

#[test]
fn find_in_chat_matches_steps_escapes_and_resets_on_switch() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    rt.click("Find");
    frame(&mut rt);
    assert!(rt.state.find_open);
    assert!(rt.find("find-in-chat").is_some());

    key(&mut rt, Key::Text("OK (0:".into()));
    assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
        n.value()
            .is_some_and(|v| v.starts_with("1 of ") && !v.contains("–"))
    }));

    rt.click("Next");
    frame(&mut rt);
    assert_eq!(rt.state.find_index, 1);

    rt.click("Prev");
    frame(&mut rt);
    assert_eq!(rt.state.find_index, 0);

    // No matches state.
    rt.update(|s, _| s.find_query.text = "zzzz-no-hit".into());
    frame(&mut rt);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("No matches"))
    );

    // Escape closes find bar and restores focus to Find button.
    rt.click("find-in-chat");
    key(&mut rt, Key::Escape);
    assert!(!rt.state.find_open);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Find"))
    );

    // Cmd+F reopens find, switching chats resets it.
    rt.update(|s, tx| {
        s.on_key(&cmd_key("f"), tx);
    });
    frame(&mut rt);
    assert!(rt.state.find_open);
    rt.click("chat-1");
    frame(&mut rt);
    assert!(!rt.state.find_open);
    assert!(rt.state.find_query.text.is_empty());
}

#[test]
fn pin_filter_composes_with_search_and_sorts_top() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    rt.click("Filter pinned");
    frame(&mut rt);
    assert!(rt.find("no-matching-chats").is_some());

    rt.click("Filter all");
    frame(&mut rt);
    rt.click("chat-2");
    frame(&mut rt);
    rt.click("Pin chat");
    frame(&mut rt);
    assert!(rt.state.pinned.contains(&2));
    assert!(rt.find("pinned-indicator").is_some());

    // Pinned chat sorts first in FilteredChats.
    let list = FilteredChats::from_state(&rt.state);
    assert_eq!(list.get(0), Some(2));

    rt.click("Filter pinned");
    frame(&mut rt);
    assert!(rt.find("chat-2").is_some());
    assert!(rt.find("chat-0").is_none());

    // Unpin clears pinned list and shows empty state.
    rt.click("Pin chat");
    frame(&mut rt);
    assert!(rt.state.pinned.is_empty());
    assert!(rt.find("no-matching-chats").is_some());
}

#[test]
fn reply_copy_shortcuts_and_char_limit() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    let bubble_key = format!("bubble-{}", HISTORY - 1);
    let first_reply = format!("reply-{}", HISTORY - 1);
    // Contextual Reply/Copy actions stay hidden until the bubble is selected.
    assert!(rt.find(&first_reply).is_none());
    rt.click(&bubble_key);
    frame(&mut rt);
    assert_eq!(rt.state.selected_message, Some(HISTORY - 1));
    assert!(rt.find(&first_reply).is_some());

    // Clicking Reply sets banner, Escape clears it and focuses composer.
    rt.click(&first_reply);
    frame(&mut rt);
    assert!(rt.state.reply_to.is_some());
    assert!(rt.state.selected_message.is_none());
    assert!(rt.find("reply-banner").is_some());

    key(&mut rt, Key::Escape);
    assert!(rt.state.reply_to.is_none());
    assert!(rt.find("reply-banner").is_none());

    // Select bubble, Reply again, and send quoted message.
    rt.click(&bubble_key);
    frame(&mut rt);
    rt.click(&first_reply);
    frame(&mut rt);
    rt.click("draft-0");
    key(&mut rt, Key::Text("Quoted answer".into()));
    key(&mut rt, Key::Enter);
    assert!(rt.state.reply_to.is_none());
    assert_eq!(rt.state.sent[&0][0].text, "Quoted answer");
    assert!(rt.state.sent[&0][0].reply_to.is_some());
    assert!(rt.find("quoted-reply").is_some());

    // Select sent bubble to reveal native Copy action.
    let sent_bubble_key = format!("bubble-{HISTORY}");
    let copy_key = format!("copy-{HISTORY}");
    assert!(rt.find(&copy_key).is_none());
    rt.click(&sent_bubble_key);
    frame(&mut rt);
    rt.click(&copy_key);
    frame(&mut rt);
    assert_eq!(rt.state.copied_index, Some(HISTORY));
    assert!(rt.find("copied-status").is_some());

    // Character counter appears at >= 3,500 chars and > 4,096 blocks send.
    rt.update(|s, _| s.draft.text = "a".repeat(3_500));
    frame(&mut rt);
    assert!(rt.find("char-counter").is_some());
    rt.update(|s, tx| {
        s.draft.text = "a".repeat(4_097);
        s.send(tx);
    });
    frame(&mut rt);
    assert_eq!(rt.state.composer_error, Some(TOO_LONG_ERROR));
    assert!(rt.find("composer-error").is_some());
    assert_eq!(rt.state.sent[&0].len(), 1);

    // Cmd+K in narrow mode returns to sidebar and targets search-chats.
    rt.set_viewport((480.0, 640.0), 2.0);
    frame(&mut rt);
    rt.update(|s, tx| {
        assert!(s.on_key(&cmd_key("k"), tx));
    });
    frame(&mut rt);
    assert!(rt.state.selected.is_none());
    assert!(rt.find("search-chats").is_some());
}

#[test]
fn settings_open_close_configure_reset_and_cmd_return() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    rt.click("Settings");
    frame(&mut rt);
    assert!(rt.state.settings_open);
    assert!(rt.find("settings").is_some());

    rt.click("settings-appearance-Dark");
    frame(&mut rt);
    assert_eq!(rt.state.appearance, Appearance::Dark);

    rt.click("settings-text-Large");
    frame(&mut rt);
    assert_eq!(rt.state.text_size, TextScale::Large);

    rt.click("settings-density-Compact");
    frame(&mut rt);
    assert_eq!(rt.state.density, Density::Compact);

    rt.click("settings-send-CmdReturn");
    frame(&mut rt);
    assert_eq!(rt.state.send_shortcut, SendShortcut::CmdReturnSends);

    // Done closes Settings and restores focus to Settings button.
    rt.click("Done");
    frame(&mut rt);
    assert!(!rt.state.settings_open);
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.label() == Some("Settings"))
    );

    // In Cmd+Return mode, plain Return inserts newline and Cmd+Return sends.
    rt.click("draft-0");
    key(&mut rt, Key::Text("Hello".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.draft.text, "Hello\n");
    assert!(!rt.state.sent.contains_key(&0));

    let mut cmd_enter = KeyEvent::from(Key::Enter);
    cmd_enter.mods.cmd = true;
    rt.key(cmd_enter);
    frame(&mut rt);
    assert_eq!(rt.state.sent[&0][0].text, "Hello\n");

    // Cmd+, reopens Settings; Reset restores defaults; Escape closes.
    rt.update(|s, tx| {
        assert!(s.on_key(&cmd_key(","), tx));
    });
    frame(&mut rt);
    assert!(rt.state.settings_open);
    rt.click("Reset to defaults");
    frame(&mut rt);
    assert_eq!(rt.state.appearance, Appearance::System);
    assert_eq!(rt.state.text_size, TextScale::Default);
    assert_eq!(rt.state.density, Density::Comfortable);
    assert_eq!(rt.state.send_shortcut, SendShortcut::ReturnSends);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Settings reset to defaults."))
    );
    key(&mut rt, Key::Escape);
    assert!(!rt.state.settings_open);
}

#[test]
fn metadata_date_dividers_unread_and_attachment_viewer() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    // Unread count on chat 1 clears when opened.
    assert!(rt.state.message_count_unread(1) > 0);
    rt.click("chat-1");
    frame(&mut rt);
    assert_eq!(rt.state.message_count_unread(1), 0);

    // Date divider labels and status formatting.
    assert_eq!(format_demo_date(0), "Today");
    assert_eq!(format_demo_date(-1), "Yesterday");
    assert!(rt.find("date-divider-0").is_some());

    // Fixture outgoing message shows "✓✓ Read" / "✓ Sent", newly sent shows "Local".
    assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
        n.value().is_some_and(|v| v.contains("✓✓ Read"))
            || n.label().is_some_and(|l| l.contains("✓✓ Read"))
    }));

    // Attach sample note in composer, send it, and verify "Local" status + viewer.
    rt.click("Attach");
    frame(&mut rt);
    assert!(rt.find("pending-attachment-banner").is_some());
    rt.click("Send");
    frame(&mut rt);
    assert!(rt.state.pending_attachment.is_none());
    assert!(rt.state.sent[&1][0].attachment.is_some());
    assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
        n.value().is_some_and(|v| v.contains("Local"))
            || n.label().is_some_and(|l| l.contains("Local"))
    }));

    // Open Attachment Viewer on the sent sample-note.txt (UTF-8 text preview).
    let view_sent = format!("view-attachment-{HISTORY}");
    rt.click(&view_sent);
    frame(&mut rt);
    assert!(rt.find("attachment-viewer").is_some());
    assert!(rt.find("viewer-text").is_some());

    // Escape closes viewer and restores focus to its opener.
    key(&mut rt, Key::Escape);
    assert!(rt.find("attachment-viewer").is_none());

    // Open procedural RGBA image preview on fixture wireframe.png.
    let view_png = format!("view-attachment-{}", HISTORY - 3);
    rt.click(&view_png);
    frame(&mut rt);
    assert!(rt.find("attachment-viewer").is_some());
    assert!(rt.find("viewer-image").is_some());
    rt.click("Close viewer");
    frame(&mut rt);
    assert!(rt.find("attachment-viewer").is_none());
}

#[test]
fn sidebar_folders_sort_new_chat_mute_archive_and_width() {
    assert_eq!(initials("Chat 42"), "C4");
    assert_eq!(initials("Alice Bob"), "AB");
    assert_eq!(initials("!!!"), "#");

    let mut rt = demo(false, (1000.0, 700.0), false);
    assert!(rt.find("monogram").is_some());

    // Create a draft on chat 0 so Drafts folder and "Draft:" preview appear.
    rt.click("draft-0");
    key(&mut rt, Key::Text("Unsent preview".into()));
    rt.click("Filter drafts");
    frame(&mut rt);
    assert!(rt.find("chat-0").is_some());
    assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
        n.value()
            .is_some_and(|v| v.contains("Draft: Unsent preview"))
            || n.label()
                .is_some_and(|l| l.contains("Draft: Unsent preview"))
    }));

    // Reset filters returns to All.
    rt.click("Reset filters");
    frame(&mut rt);
    assert_eq!(rt.state.folder, Folder::All);

    // Mute and Archive chat 0; archived chat is hidden from All and appears in Archived.
    rt.click("Mute chat");
    frame(&mut rt);
    assert!(rt.state.muted.contains(&0));
    rt.click("Archive chat");
    frame(&mut rt);
    assert!(rt.state.archived.contains(&0));
    assert!(rt.find("chat-0").is_none());

    rt.click("Filter archived");
    frame(&mut rt);
    assert!(rt.find("chat-0").is_some());
    assert!(rt.find("archived-indicator").is_some());
    rt.click("Archive chat");
    frame(&mut rt);
    assert!(rt.find("no-matching-chats").is_some());
    rt.click("Filter all");
    frame(&mut rt);

    // Sort chats cycles Recent -> Unread first -> Name A-Z keeping pinned on top.
    rt.update(|s, _| {
        s.pinned.insert(5);
    });
    frame(&mut rt);
    rt.click("Sort chats");
    frame(&mut rt);
    assert_eq!(rt.state.sort_order, SortOrder::UnreadFirst);
    assert_eq!(FilteredChats::from_state(&rt.state).get(0), Some(5));
    rt.click("Sort chats");
    frame(&mut rt);
    assert_eq!(rt.state.sort_order, SortOrder::NameAsc);
    assert_eq!(FilteredChats::from_state(&rt.state).get(0), Some(5));

    // New local chat inline creation + Escape cancel.
    rt.click("New chat");
    frame(&mut rt);
    assert!(rt.find("new-chat-name").is_some());
    key(&mut rt, Key::Escape);
    assert!(!rt.state.new_chat_open);

    rt.click("New chat");
    frame(&mut rt);
    key(&mut rt, Key::Text("Weekend notes".into()));
    key(&mut rt, Key::Enter);
    assert!(!rt.state.new_chat_open);
    assert_eq!(rt.state.custom_chats.len(), 1);
    assert_eq!(rt.state.selected, Some(CHAT_COUNT));

    // Mark all read clears unread count and announces status.
    assert!(total_unread_count(&rt.state) > 0);
    rt.click("Mark all read");
    frame(&mut rt);
    assert_eq!(total_unread_count(&rt.state), 0);
    assert!(rt.find("sidebar-status").is_some());

    // Sidebar width setting updates width and resets with Reset to defaults.
    rt.click("Settings");
    frame(&mut rt);
    rt.click("settings-width-Wide");
    frame(&mut rt);
    assert_eq!(rt.state.sidebar_width, SidebarWidth::Wide);
    assert_eq!(rt.state.sidebar_width.width(), 340.0);
    rt.click("Reset to defaults");
    frame(&mut rt);
    assert_eq!(rt.state.sidebar_width, SidebarWidth::Standard);
    assert_eq!(rt.state.sidebar_width.width(), 280.0);
}

#[test]
fn text_selection_and_viewer_copy_text() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    // Click still toggles contextual actions on a bubble with selectable text.
    let bubble_key = format!("bubble-{}", HISTORY - 1);
    rt.click(&bubble_key);
    frame(&mut rt);
    assert_eq!(rt.state.selected_message, Some(HISTORY - 1));
    assert!(rt.find(&format!("reply-{}", HISTORY - 1)).is_some());

    // Cmd+C does not crash or clear the bubble selection.
    rt.key(cmd_key("c"));
    frame(&mut rt);
    assert_eq!(rt.state.selected_message, Some(HISTORY - 1));

    // Open text attachment viewer and click Copy text.
    let view_txt = format!("view-attachment-{}", HISTORY - 10);
    rt.click("chat-1");
    frame(&mut rt);
    rt.click("Attach");
    frame(&mut rt);
    rt.click("Send");
    frame(&mut rt);
    let view_sent = format!("view-attachment-{HISTORY}");
    rt.click(&view_sent);
    frame(&mut rt);
    assert!(rt.find("Copy attachment text").is_some());
    rt.click("Copy attachment text");
    frame(&mut rt);
    assert!(rt.state.viewer_copied);
    assert!(rt.find("viewer-copied-status").is_some());

    // Close resets viewer_copied.
    rt.click("Close viewer");
    frame(&mut rt);
    assert!(!rt.state.viewer_copied);
    let _ = view_txt;
}

#[test]
fn diagnostics_panel_opens_refreshes_and_closes_on_escape() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    assert!(rt.find("diagnostics").is_none());

    // Feed synthetic samples and system info (no subprocesses in tests).
    rt.update(|s, _| {
        s.diagnostics.record_sample(diagnostics::Sample {
            cpu_pct: 4.5,
            rss_kib: 48 * 1024,
            footprint_bytes: Some(54 * 1024 * 1024),
        });
        s.diagnostics.record_sample(diagnostics::Sample {
            cpu_pct: 12.0,
            rss_kib: 52 * 1024,
            footprint_bytes: Some(58 * 1024 * 1024),
        });
        s.diagnostics.set_system_info(diagnostics::SystemInfo {
            cores: 8,
            total_ram_bytes: Some(16 * 1024 * 1024 * 1024),
            disk_used_bytes: Some(120 * 1024 * 1024 * 1024),
            disk_total_bytes: Some(512 * 1024 * 1024 * 1024),
        });
    });

    // Open via Diagnostics button in sidebar footer.
    rt.click("Diagnostics");
    frame(&mut rt);
    assert!(rt.state.diagnostics_open);
    assert!(rt.find("diagnostics").is_some());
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

    // Toggle Pause / Resume live updates.
    assert!(!rt.state.diagnostics_paused);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Live (2s)"))
    );
    rt.click("Toggle diagnostics live");
    frame(&mut rt);
    assert!(rt.state.diagnostics_paused);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Paused"))
    );

    // Refresh button still works while paused.
    rt.click("Refresh diagnostics");
    frame(&mut rt);
    assert!(rt.find("diagnostics-status").is_some());

    rt.click("Toggle diagnostics live");
    frame(&mut rt);
    assert!(!rt.state.diagnostics_paused);
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("Live (2s)"))
    );

    // Escape closes and restores focus to Diagnostics button.
    key(&mut rt, Key::Escape);
    assert!(!rt.state.diagnostics_open);
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(|(id, node)| {
        *id == tree.focus && node.label() == Some("Resources and Diagnostics")
    }));

    // Cmd+Shift+D toggles Diagnostics open and closed, including on narrow viewport.
    rt.set_viewport((480.0, 640.0), 2.0);
    frame(&mut rt);
    let mut toggle = cmd_key("d");
    toggle.mods.shift = true;
    rt.update(|s, tx| {
        assert!(s.on_key(&toggle, tx));
    });
    frame(&mut rt);
    assert!(rt.state.diagnostics_open);
    assert!(rt.find("diagnostics").is_some());
    rt.update(|s, tx| {
        assert!(s.on_key(&toggle, tx));
    });
    frame(&mut rt);
    assert!(!rt.state.diagnostics_open);
}

#[test]
fn sidebar_rail_shortcuts_and_2line_rows() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    assert!(rt.find("folder-rail").is_some());
    assert!(rt.find("sidebar-header").is_some());
    assert!(rt.find("chat-list-column").is_some());

    // Cmd+1..5 switches between all 5 folders.
    for (digit, expected) in [
        ("2", Folder::Unread),
        ("3", Folder::Pinned),
        ("4", Folder::Drafts),
        ("5", Folder::Archived),
        ("1", Folder::All),
    ] {
        rt.update(|s, tx| {
            assert!(s.on_key(&cmd_key(digit), tx));
        });
        frame(&mut rt);
        assert_eq!(rt.state.folder, expected);
    }

    // Alt+Down / Alt+Up switches to next / previous chat.
    let mut alt_down = KeyEvent::from(Key::Down);
    alt_down.mods.alt = true;
    let mut alt_up = KeyEvent::from(Key::Up);
    alt_up.mods.alt = true;
    rt.update(|s, tx| {
        assert!(s.on_key(&alt_down, tx));
    });
    frame(&mut rt);
    assert_eq!(rt.state.selected, Some(1));
    rt.update(|s, tx| {
        assert!(s.on_key(&alt_up, tx));
    });
    frame(&mut rt);
    assert_eq!(rt.state.selected, Some(0));

    // Narrow layout keeps rail visible when viewing list.
    rt.set_viewport((480.0, 640.0), 2.0);
    frame(&mut rt);
    rt.click("Chats");
    frame(&mut rt);
    assert!(rt.find("folder-rail").is_some());
    assert!(rt.find("chat-list-column").is_some());
}

#[test]
fn rich_formatting_link_confirm_and_edit_delete() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    // Verify rich fixture blocks (URL + inline code at HISTORY - 1, fenced block at HISTORY - 2).
    let (body_url, _) = message_body_and_quote(&rt.state, 0, HISTORY - 1);
    assert!(body_url.contains("https://example.invalid/docs"));
    assert!(body_url.contains("`cargo test --offline`"));
    let (body_code, _) = message_body_and_quote(&rt.state, 0, HISTORY - 2);
    assert!(matches!(
        parse_rich_blocks(&body_code).as_slice(),
        [
            RichBlock::Paragraph(_),
            RichBlock::CodeBlock(_),
            RichBlock::Paragraph(_)
        ]
    ));

    // Verify rich message bubbles (URL + inline code and code block) stay within bubble bounds.
    for idx in [HISTORY - 1, HISTORY - 2] {
        let (bubble, _) = rt
            .presented(&format!("bubble-{idx}"))
            .unwrap_or_else(|| panic!("missing bubble-{idx}"));
        let (body, _) = rt
            .presented(&format!("bubble-{idx}/body"))
            .unwrap_or_else(|| panic!("missing body for bubble-{idx}"));
        assert!(
            bubble[2] <= MAX_BUBBLE_WIDTH + 0.5,
            "bubble-{idx} width {} exceeded {MAX_BUBBLE_WIDTH}",
            bubble[2]
        );
        assert!(
            body[0] + body[2] <= bubble[0] + bubble[2] + 0.5,
            "bubble-{idx} body right edge {} exceeded bubble right edge {}",
            body[0] + body[2],
            bubble[0] + bubble[2]
        );
    }

    // Open external link confirmation and cancel via Escape.
    rt.click(&format!("link-{}-0-1", HISTORY - 1));
    frame(&mut rt);
    assert_eq!(
        rt.state.confirm_link.as_deref(),
        Some("https://example.invalid/docs")
    );
    assert!(rt.find("confirm-link").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.confirm_link.is_none());

    // Send a local message, edit it in place, then delete via inline confirm.
    rt.click("draft-0");
    key(&mut rt, Key::Text("Initial text".into()));
    key(&mut rt, Key::Enter);
    let sent_idx = HISTORY;
    rt.click(&format!("bubble-{sent_idx}"));
    frame(&mut rt);
    rt.click(&format!("edit-{sent_idx}"));
    frame(&mut rt);
    assert_eq!(rt.state.editing_message, Some(sent_idx));
    assert!(rt.find("editing-banner").is_some());
    rt.update(|s, _| s.draft.text = "Edited text".into());
    key(&mut rt, Key::Enter);
    assert!(rt.state.editing_message.is_none());
    assert_eq!(rt.state.sent[&0][0].text, "Edited text");

    rt.click(&format!("bubble-{sent_idx}"));
    frame(&mut rt);
    rt.click(&format!("delete-{sent_idx}"));
    frame(&mut rt);
    assert_eq!(rt.state.confirm_delete, Some(sent_idx));
    rt.click(&format!("confirm-delete-{sent_idx}"));
    frame(&mut rt);
    assert!(rt.state.deleted_messages.contains(&(0, sent_idx)));
}

#[test]
fn info_panel_jump_latest_drop_file_and_o1_unread() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    // O(1) inclusion-exclusion unread count must match brute force exactly.
    let check_unread = |s: &State| {
        let expected = (0..CHAT_COUNT)
            .filter(|&c| !s.archived.contains(&c) && s.message_count_unread(c) > 0)
            .count();
        assert_eq!(total_unread_count(s), expected);
    };
    check_unread(&rt.state);
    rt.update(|s, _| {
        s.read_chats.insert(1);
        s.read_chats.insert(5);
        s.archived.insert(1);
        s.archived.insert(3);
    });
    check_unread(&rt.state);

    // Jump to latest bar appears when viewing older history.
    assert!(rt.find("jump-to-latest-bar").is_none());
    rt.click("Older");
    frame(&mut rt);
    assert!(rt.find("jump-to-latest-bar").is_some());
    rt.click("Jump to latest");
    frame(&mut rt);
    assert_eq!(rt.state.page, 0);
    assert!(rt.find("jump-to-latest-bar").is_none());

    // Chat Info panel drawer opens, lists shared files, and opens Viewer.
    rt.click("Info");
    frame(&mut rt);
    assert!(rt.find("info-panel").is_some());
    let info_view_png = format!("info-view-{}", HISTORY - 3);
    assert!(rt.find(&info_view_png).is_some());
    rt.click(&info_view_png);
    frame(&mut rt);
    assert!(rt.find("attachment-viewer").is_some());
    assert!(rt.find("viewer-image").is_some());
    rt.click("Close viewer");
    frame(&mut rt);
    rt.click("Close info");
    frame(&mut rt);
    assert!(rt.find("info-panel").is_none());

    // Drag-and-drop safe temp file populates pending_attachment without auto-sending.
    let tmp_dir = std::env::temp_dir().join(format!("telerush-drop-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let tmp_file = tmp_dir.join("dropped.txt");
    std::fs::write(&tmp_file, "Dropped sample text").unwrap();
    let file_clone = std::fs::canonicalize(&tmp_file).unwrap();
    rt.update(move |s, tx| s.on_drop_files(&[file_clone], tx));
    frame(&mut rt);
    assert!(rt.state.pending_attachment.is_some());
    assert_eq!(
        rt.state.pending_attachment.as_ref().unwrap().file_name,
        "dropped.txt"
    );
    assert!(rt.find("pending-attachment-banner").is_some());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn demo_community_topics_and_readonly_channel() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    rt.update(|s, tx| s.select_chat(Some(DEMO_COMMUNITY_CHAT), tx));
    frame(&mut rt);
    assert!(rt.find("topics-list").is_some());
    assert!(rt.find("demo-topic-1").is_some());

    // Open General topic, enter draft, switch back via Escape.
    rt.click("demo-topic-1");
    frame(&mut rt);
    assert!(rt.find("topic-header").is_some());
    rt.update(|s, _| s.draft.text = "Community draft".into());
    key(&mut rt, Key::Escape);
    assert!(rt.find("topics-list").is_some());
    assert_eq!(rt.state.demo_topic_drafts[&1].text, "Community draft");

    // Closed topic shows read-only notice.
    rt.click("demo-topic-3");
    frame(&mut rt);
    assert!(rt.find("read-only").is_some());

    // Channel shows read-only banner.
    rt.update(|s, tx| s.select_chat(Some(DEMO_CHANNEL_CHAT), tx));
    frame(&mut rt);
    assert!(rt.find("read-only").is_some());
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn sidebar_chat_right_click_context_menu() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    let (x, y) = rt.find("chat-1").expect("missing chat-1");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some(), "menu did not open at ({x}, {y})");
    rt.resolve_popup(Some("pin")).unwrap();
    frame(&mut rt);
    assert!(rt.state.pinned.contains(&1));

    rt.settle_all();
    frame(&mut rt);
    let (x, y) = rt.find("chat-1").expect("missing chat-1 after pin");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(
        rt.popup_menu().is_some(),
        "menu did not open for mute at ({x}, {y})"
    );
    rt.resolve_popup(Some("mute")).unwrap();
    frame(&mut rt);
    assert!(rt.state.muted.contains(&1));

    rt.settle_all();
    frame(&mut rt);
    let (x, y) = rt.find("chat-1").expect("missing chat-1 after mute");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some(), "menu did not open for info");
    rt.resolve_popup(Some("info")).unwrap();
    frame(&mut rt);
    assert!(rt.state.info_open);
    assert_eq!(rt.state.selected, Some(1));

    rt.settle_all();
    frame(&mut rt);
    let (x, y) = rt.find("chat-1").expect("missing chat-1 after info");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some(), "menu did not open for archive");
    rt.resolve_popup(Some("archive")).unwrap();
    frame(&mut rt);
    assert!(rt.state.archived.contains(&1));
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn bubble_right_click_context_menu() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    let bubble_key = format!("bubble-{}", HISTORY - 1);
    let (x, y) = rt.find(&bubble_key).expect("missing latest bubble");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(Some("reply")).unwrap();
    frame(&mut rt);
    assert!(rt.state.reply_to.is_some());
    assert_eq!(rt.key_warnings().unwrap(), &[] as &[String]);
}

#[test]
fn forward_message_picker_dispatches_and_closes() {
    let mut rt = demo(false, (1000.0, 700.0), false);
    let bubble_key = format!("bubble-{}", HISTORY - 1);
    let (x, y) = rt.find(&bubble_key).expect("missing latest bubble");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frame(&mut rt);
    rt.resolve_popup(Some("forward")).unwrap();
    frame(&mut rt);
    assert!(rt.find("forward-picker").is_some());
    rt.click("forward-to-1");
    frame(&mut rt);
    assert!(rt.find("forward-picker").is_none());
    assert!(rt.state.sent[&1][0].text.starts_with("Forwarded: "));
}
