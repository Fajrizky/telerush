# TeleRush desktop design

TeleRush should feel like reading a transcript. A steady left edge makes it easy to find the next speaker, and a fixed composer keeps the reply action in reach.

**Target: calm and concise. ENERGY 1 / RHYTHM 1 / MOTION 1.** Use one teal accent, repeat a predictable row layout and limit motion to hover feedback. With Reduce Motion, change hover states instantly.

## Where the prototypes differ

The four macOS demos use synthetic chats and keep sends in memory. Rune has a separate `--login` mode that never shows demo messages. Blood shows the newest message first. Iced puts it at the bottom. Rune keeps drafts by chat, while Blood and Iced clear them on a switch. The rules below describe the target for comparison, not features shared by all four builds.

## Reading and replying

- At 1000 × 700 pt, give the chat list 280 pt and the conversation the remaining width. Scroll the two panes independently so reading history never moves the selected chat. Keep the conversation title and history controls above the transcript.
- Put the chat name above a single-line preview. Allow at least 52 pt per row, with 12 pt horizontal insets. Truncate the preview first and expose the full name in the conversation header.
- Read from oldest to newest. Put incoming messages in neutral, left-aligned bubbles and **You** messages in selected-teal, right-aligned bubbles. Keep the sender name visible at the start of each group so direction is not communicated by color alone. Cap each bubble at 560 pt times text scale; keep text, attachments, download actions and transfer status together. Leave 4 pt between messages from one speaker and 12 pt before a speaker change.
- Use the macOS system font at 15/21 pt for messages, 14/19 pt semibold for names and 13/18 pt for previews and positions (size/line height). Use tabular digits for page positions to prevent shifts. Respect larger text settings and grow rows to fit.
- Inset the transcript and composer by 16 pt. Wrap message text, including long URLs, at the available width or about 72 characters, whichever is shorter. Let the composer grow to five lines, then scroll internally so the last reply stays visible.
- Below 720 pt wide, show one pane at a time. **Chats** returns to the selected row and restores list scroll and focus. Keep each chat's draft in memory across switches and resizing so a reply cannot move to another recipient.

## Color

Follow macOS appearance. Each cell lists foreground on background. Teal identifies the current chat, keyboard focus and the enabled Send action. Keep the rest neutral so attention stays on the text. See [BRANDING.md](BRANDING.md) for the named color tokens and official *The Swift Transcript* icon and wordmark specifications.

| Use | Light | Dark |
| --- | --- | --- |
| Messages, header, composer | `#192322` on `#FFFFFF` | `#F1F5F4` on `#151B1B` |
| Positions and help text | `#505D5C` on `#FFFFFF` | `#B1BFBD` on `#151B1B` |
| Chat name | `#192322` on `#F3F6F5` | `#F1F5F4` on `#202827` |
| Preview | `#505D5C` on `#F3F6F5` | `#B1BFBD` on `#202827` |
| Selected name and checkmark | `#00695F` on `#D8EFEB` | `#71DECB` on `#183D38` |
| Selected preview | `#505D5C` on `#D8EFEB` | `#B1BFBD` on `#183D38` |
| Send label | `#FFFFFF` on `#00695F` | `#151B1B` on `#71DECB` |

Use the selected name color for a 2 pt focus ring on the transcript, list or selection background. Leave a 2 pt gap around Send so the ring stays distinct from the fill. Underline action labels on hover. Keep the selection checkmark visible when focus moves elsewhere.

Offer System, Light and Dark in appearance settings. Default to System so the window follows the user's Mac. Keep the draft, reading position and keyboard focus when the theme changes.

## Controls and feedback

Tab and Shift+Tab move between the list, history controls, transcript, composer and Send. Arrow keys move within the list; Return opens a chat. In the composer, Return sends once and Shift+Return inserts a line break. Let the input method finish composing text before handling shortcuts.

Label the composer “Message” and expose control names, roles, selection and disabled states to VoiceOver. Use native buttons with a 44 × 44 pt minimum hit area. Keep the visible label compact by including padding in the hit area. Support Space and Return on focused buttons and Escape to close a dialog and restore focus to its opener.

| State | Expected behavior |
| --- | --- |
| Demo open | Show “Local demo. Messages disappear when you quit.” Never imply delivery or read status. |
| No selection or no messages | Prompt “Choose a chat to read its messages.” In an empty chat, show “No messages yet. Write the first message below.” Keep `--empty` blank for benchmarks. |
| Reading history | Older and Newer preserve the reading position where pages overlap. Disable unavailable directions. Latest returns to the bottom. Announce the visible range without reading the whole page aloud. |
| Preparing history or failure | If a wait is noticeable, show “Loading earlier messages…” in place. On failure, keep the current page and offer “Couldn’t load earlier messages. Try again.” Make Try again repeat the failed action. |
| Local send | Disable Send for blank text. On success, clear only that draft, show the latest message and retain composer focus. On failure, keep the text and explain how to retry. |

## Acceptance checks

### Rune inbox refinement

The login window uses native title-bar space, keeping content clear of macOS
window controls. The inbox does not repeat the app name in a second toolbar.
Account actions live in a sidebar footer disclosure; Escape closes it and
returns focus to Account. At narrow widths, Chats returns to that sidebar.

Chat rows are 64 pt at the default text size, growing with text scale. A
title-first conversation header keeps the recipient visible before the quiet
44 pt history actions, including while opening a chat or confirming a file.
Each message bubble, including sender names, files and transfer feedback, is
limited to 560 pt times text scale. Incoming bubbles sit on the steady left
edge; outgoing bubbles align right on the selected-teal surface. System type,
moderate rounding and the existing light/dark palette keep this treatment
quiet and readable without adding artwork or delivery ticks.

The fixed composer stacks its actions below the input when the conversation
is narrower than 520 pt times text scale. Send is the primary filled action;
Attach and history actions remain neutral. Local composer errors stay next
to the input; unclassified server notices are not relabeled as history errors.

### Rune sidebar, settings, icons, and diagnostics

- **Folder rail and 2-line chat rows**: A slim vertical folder rail (`56 pt`
  wide, `52 pt` narrow) separates folder filters (`All`, `Unread`, `Pinned`,
  `Drafts`, `Archived`/`Muted`) and bottom utility entries (`Diagnostics`,
  `Settings`) from the chat list column. Chat rows pair a calm neutral/teal
  monogram badge (`36 pt` Comfortable, `32 pt` Compact) with a 2-line layout
  (title + tabular timestamp on line 1; preview or teal `Draft:` / `Typing…`
  + quiet status icons and unread pill on line 2).
- **GPU vector icons**: Compact toolbar, rail, header, composer, and bubble
  actions use minimal `24x24` stroke/fill vector icons rendered inside
  `44 × 44 pt` hit areas with explicit VoiceOver labels and 2 pt teal focus
  rings. Destructive or security confirmations remain labeled text buttons.
- **Settings**: A dedicated Settings pane (`Cmd+,`) controls Appearance
  (`System`/`Light`/`Dark`), Text size (`0.9x` to `1.3x`), Message density
  (`Comfortable`/`Compact`), Sidebar width (`240`/`280`/`340 pt`), and Send
  shortcut (`Return` vs `Cmd+Return`), persisted locally in `settings.json`.
- **Resources & Diagnostics**: An opt-in panel (`Cmd+Shift+D`) displays local
  CPU, macOS Physical Footprint, RSS, disk usage, and app counts with calm
  single-teal sparklines and staggered live polling that stops completely when
  paused or closed.

1. Test both appearances at 1000 × 700 and 480 × 640 pt. Resize across 720 pt with a draft open. Check enlarged text, emoji and an unbroken URL for clipping or horizontal scrolling.
2. With the keyboard alone, open a chat, page back, return to Latest, switch chats and send. Confirm draft isolation, visible focus, correct VoiceOver announcements and no accidental send during text composition.
3. Check every text pair for at least 4.5:1 contrast and focus rings for at least 3:1 against adjacent surfaces. Verify selection without color and hover with Reduce Motion.
4. Exercise empty, first page, last page and failure states with local data. Record unsupported cases per prototype rather than counting them as passes.
