# TeleRush

TeleRush is an experimental, unofficial desktop client for Telegram.
The four macOS demos use synthetic chats. Messages stay local. Only the
Rune prototype has a separate, opt-in [account login](#account-login).
Never enter credentials in a demo conversation.

## Try the Rune prototype

From the project root on Apple Silicon, with Rust and dependencies cached:

```sh
cargo build --offline --locked --release --manifest-path prototypes/rune/Cargo.toml
./prototypes/rune/target/release/telerush-rune
```

Other prototypes: [Blood](prototypes/blood/README.md), [Iced](prototypes/iced/README.md),
and [Slint](prototypes/slint/README.md). All support `--empty` for a blank
window. With the [local TDLib build](native/tdlib/README.md), `--tdlib-check`
tests the text parser without opening a window. `--tdlib` runs that check
before opening the demo. Neither option starts a Telegram session.

### Building from source

Install a current Rust toolchain on Apple Silicon macOS. The commands in this
repository use `--offline --locked` once Cargo dependencies are cached locally;
for a first build on a fresh machine, run `cargo fetch --locked --manifest-path prototypes/rune/Cargo.toml`
and `cargo fetch --locked --manifest-path fixtures/Cargo.toml` before building
offline. See [CONTRIBUTING.md](CONTRIBUTING.md) for local checks and rules.

## Account login

**This mode uses your real Telegram account.** Once connected, TeleRush
loads conversations over the network. Messages and files you send reach
real recipients. Reading history and transferring files can use mobile data.
For synthetic chats, launch the binary without arguments.

1. Build Rune as above and prepare the [local TDLib library](native/tdlib/README.md).
   Check it with `./prototypes/rune/target/release/telerush-rune --tdlib-check`.
   This command does not connect to Telegram.
2. Packaged builds include the TeleRush application API pair at build time.
   Source/direct builds can use an existing API pair in Keychain; without a
   valid embedded or stored pair, that build cannot connect.
3. Start the separate login window:

   ```sh
   ./prototypes/rune/target/release/telerush-rune --login
   ```

4. Choose **Connect**. An embedded build uses its pair without reading API
   credentials from Keychain; a build without an embedded pair can use its
   existing stored pair. An existing session can open without a new QR code.
 5. If you see a QR code, open Telegram on your
   phone, go to **Settings > Devices > Link Desktop Device** and scan the
   current QR code. If Telegram requests two-step verification, enter your
   password only in the password field. Never share a login QR or screenshot.

Closing the window keeps your session for next time. Logout confirms only
that TeleRush signed out locally. Check **Settings > Devices** on your phone
and terminate any remaining TeleRush session there. Check the same list
if you scanned a QR code just before cancelling. The phone may already
have approved the session.
Read the [security guidance](SECURITY.md) before testing.
See [privacy and local-data handling](PRIVACY.md) for storage, logout cleanup,
notifications and release limitations.

## Using the inbox

Start with **Saved Messages** for a private test. Check the chat title
before sending. Use your phone to verify that a message arrived. Close the
window, reopen with `--login`, and choose **Connect** to check whether TDLib
restores the session. The demo and the live inbox never share conversations.

The inbox targets the main list of private chats and regular groups.
Channels and secret chats are outside this build. Use the history controls
to read older messages or return to the latest messages. A gap in the local
history does not mean Telegram deleted the conversation.

Rune includes a slim vertical folder rail (`All`, `Unread`, `Pinned`,
`Drafts`, and `Archived` in demo / `Muted` in live mode), real-time chat
search, chat sorting, in-chat message search (`Find`), native drag-select
copying, inline code and fenced code blocks, confirmed external links,
in-place message Edit and Delete (outgoing messages), Chat Info with shared
files, drag-and-drop attachments, an in-app Attachment Viewer, persistent
Settings, and an on-demand **Resources & Diagnostics** panel.

### Keyboard shortcuts (Rune)

- `Cmd+1` to `Cmd+5`: switch sidebar folders
- `Alt+Up` / `Alt+Down`: step to previous or next chat in the filtered list
- `Cmd+K`: focus chat search (returns to sidebar in narrow view)
- `Cmd+F`: open and focus in-chat message search
- `Cmd+,`: open Settings (appearance, text size, density, sidebar width, send shortcut)
- `Cmd+Shift+D`: toggle Resources & Diagnostics
- `Escape`: close active disclosure, confirmation, viewer, Settings, or Diagnostics

Read receipts apply to incoming messages in the committed visible viewport when
the window regains focus. Changing the viewport while already focused does not
currently trigger a read receipt; see the [privacy notice](PRIVACY.md).

TeleRush checks the selected file size before upload: up to 10 MiB for
JPEG or PNG photos and 20 MiB for documents. Check the file and recipient
before confirming. Keep the file unchanged until the transfer finishes.
Requested downloads export up to 20 MiB to `~/Downloads/TeleRush-*.download`.
That limit applies to the exported file, not your total network traffic or
TDLib cache. Treat incoming files as untrusted.

Desktop notifications are optional and only work while TeleRush is running.
The alert does not include the sender, chat or message. To test, enable
alerts and have someone send a message to a different, unmuted chat.
If macOS suppresses the banner, check Focus and System Settings >
Notifications. macOS may attribute local AppleScript notifications to
Script Editor rather than TeleRush.

## Verify locally

```sh
cargo test --offline --locked --manifest-path fixtures/Cargo.toml
python3 -B -m unittest discover -s benchmarks
```

See the [RAM measurements](benchmarks/2026-12-27-ram.md), [benchmark protocol](benchmarks/README.md),
[roadmap](ROADMAP.md), and [contributor guide](CONTRIBUTING.md).

Planned repository: `Fajrizky/telerush`. The distribution targets are
`TeleRush.app` and bundle ID `io.github.fajrizky.telerush`. No release has been published.

Licensed under [Apache-2.0](LICENSE).
