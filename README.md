<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/branding/telerush-wordmark-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/branding/telerush-wordmark-light.svg">
  <img alt="TeleRush" src="docs/branding/telerush-wordmark-light.svg" width="320">
</picture>

**A calmer Telegram client for desktop.**

An unofficial, lightweight desktop client project for Telegram, built around native UI prototypes and shared synthetic chat data.

We compare four native desktop prototypes against the same synthetic history. In the Apple Silicon macOS benchmark, the leading build (Rust + Rune + TDLib) opens a 100,000-message chat demo at a **58 MiB** median physical footprint across 176 launches.

[![Status: early alpha](https://img.shields.io/badge/status-early%20alpha-505D5C?style=flat-square)](#status-and-license)
[![Platform: macOS · Linux · Windows](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-00695F?style=flat-square)](#status-and-license)
[![TDLib: 1.8.72](https://img.shields.io/badge/TDLib-1.8.72-00695F?style=flat-square)](native/tdlib/README.md)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-505D5C?style=flat-square)](LICENSE)

[Why TeleRush](#why-telerush) · [Benchmarks](#benchmarks) · [How it works](#how-it-works) · [Inside Rune](#inside-the-rune-app) · [Quick start](#quick-start) · [Live login](#trying-your-real-telegram-account) · [Roadmap](#where-the-project-is-headed)

[English](README.md) · [Bahasa Indonesia](README.id.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)

</div>

> [!NOTE]
> TeleRush is an unofficial, experimental desktop project comparing four native UI prototypes. No production toolkit has been selected, and platform support varies by prototype. For a safe first look, run Rune with `--demo`; launching Rune without that flag can connect to a real Telegram account.

## Quick start

This is the **macOS Apple Silicon quick-start path for Rune**, not a universal desktop build command. It requires Xcode Command Line Tools and a current Rust toolchain. Linux and Windows release artifacts are experimental; see [Status and license](#status-and-license) for their scope.

Commands here use `--offline --locked` once Cargo dependencies are cached locally. On a brand-new machine, download the locked dependencies first, then build and open Rune offline:

```sh
# First time only (caches locked Cargo dependencies):
cargo fetch --locked --manifest-path app/Cargo.toml
cargo fetch --locked --manifest-path fixtures/Cargo.toml

# Build and launch Rune offline demo:
cargo build --offline --locked --release --manifest-path app/Cargo.toml
./app/target/release/telerush-rune --demo
```

Want to try the other stacks? Check out [Blood](prototypes/blood/README.md), [Iced](prototypes/iced/README.md), or [Slint](prototypes/slint/README.md).

## Why TeleRush

| Idea | What it looks like in practice |
| --- | --- |
| Measure RAM instead of guessing | We built four native Apple Silicon prototypes against the exact same fake chat history and ran 176 timed launches. Rust + Rune + TDLib leads at 58 MiB, which is 37 MiB lighter than the Slint prototype on the same screen. |
| Made to read like a transcript | Steady left edge, calm light and dark macOS colors, one teal accent for focus and selection, 44 × 44 pt buttons with VoiceOver labels, and full keyboard control. |
| Safe offline sandbox | Blood, Iced, and Slint run offline only. Rune supports an explicit `--demo` flag for fake local chats, while normal launch opens directly into live login/chat. |
| See what the app is using | Press `Cmd+Shift+D` in Rune to open Resources & Diagnostics. It shows live CPU, RAM, and disk numbers while you want them, and stops polling completely when you close or pause it. |

## Benchmarks

Right after launch, Rust + Rune + TDLib uses the least RAM on the full chat demo (**58 MiB**), just ahead of Blood (**60 MiB**). If you only open a blank window without TDLib, Blood is the lightest (**35 MiB**).

```mermaid
xychart-beta
    title "Memory Used After Launch (Lower is Better, MiB)"
    x-axis ["Rust + Rune", "Blood", "Rust + Iced", "Rust + Slint"]
    y-axis "RAM (MiB)" 0 --> 100
    bar [58, 60, 71, 95]
    line [42, 35, 64, 85]
```

Bars show the full chat demo with TDLib loaded (`58`, `60`, `71`, `95` MiB). The line shows an empty window baseline without TDLib (`42`, `35`, `64`, `85` MiB).

| Prototype | Empty (MiB) | Empty + TDLib (MiB) | Chat demo (MiB) | Chat demo + TDLib (MiB) | Chat demo + TDLib (visual) |
| --- | ---: | ---: | ---: | ---: | --- |
| **Rust + Rune** | **42** | **43** | **56** | **58** | `██████░░░░` 58 MiB |
| Blood | 35 | 37 | 58 | 60 | `██████░░░░` 60 MiB |
| Rust + Iced | 64 | 65 | 69 | 71 | `███████░░░` 71 MiB |
| Rust + Slint | 85 | 87 | 94 | 95 | `█████████░` 95 MiB |

These are **Apple Silicon macOS measurements**, not cross-platform results. We ran them on an arm64 Mac (macOS 27.2.1) with a 1000 × 700 window across 176 launches (1 warmup and 10 measured runs per row). TDLib mode loads `libtdjson` 1.8.72 and runs a quick text-parser check (`getTextEntities`).

One honest caveat: these numbers measure macOS *physical footprint* (the real memory cost reported for a single process) about 3 seconds after launch. They do not yet tell us about long-term idle RAM, startup speed, scrolling smoothness, or real account syncing. That is why Rust + Rune + TDLib is our leading candidate, not the final pick yet. You can dig into the details in the [full benchmark report](benchmarks/2026-12-27-ram.md) and [benchmark protocol](benchmarks/README.md).

## How it works

Demo mode and live Telegram mode stay completely separate. Messages from a real account never mix with the fake demo chats.

```mermaid
flowchart LR
    subgraph Demo["Offline Demo (--demo on Rune)"]
        A["Run demo prototype<br/>(or telerush-rune --demo)"] --> B["Fake local chats<br/>(1,000 chats, no network)"] --> C["macOS Demo Window"]
    end

    subgraph Live["Live Account (Rune Default)"]
        D["Run TeleRush / telerush-rune"] --> E["Local TDLib 1.8.72<br/>+ local database.key"] --> F["Telegram Servers"] --> G["Live Inbox Window"]
    end
```

Here is how the four prototypes compare today:

| Prototype | Built with | Sidebar | Drafts | Modes |
| --- | --- | --- | --- | --- |
| [Rune](app/Cargo.toml) | Rust + Rune | Virtualized (renders visible rows) | Saved per chat | Live login (default) and `--demo` |
| [Blood](prototypes/blood/README.md) | Blood (`ui.app`, Clang 16+) | 1,000 buttons (all created up front) | Cleared when switching | Offline demo only |
| [Iced](prototypes/iced/README.md) | Rust + Iced 0.14 (`tiny-skia`) | Scrolling list | Cleared when switching | Offline demo only |
| [Slint](prototypes/slint/README.md) | Rust + Slint 1.19.1 (`winit` + `FemtoVG`) | Scrolling list | Cleared when switching | Offline demo only (see Slint license note) |

## Inside the Rune app

Here is how Rune arranges its three-pane window on macOS:

```text
┌────────┬──────────────────────┬──────────────────────────────────────────┐
│  All   │  Search chats...     │  Chat Title         Older  Newer  Latest │
│ Unread ├──────────────────────┼──────────────────────────────────────────┤
│ Pinned │ [AB] Alice     10:42 │  ┌─────────────────────────┐             │
│ Drafts │      See you at 5!   │  │ Alice                   │             │
│  Mute  │                      │  │ Did you check the build?│             │
│        │ [CD] Dev Team  09:15 │  └─────────────────────────┘             │
│        │      Draft: Pushing  │                  ┌─────────────────────┐ │
│        │                      │                  │ You                 │ │
│        │ [EF] Notes     Mon   │                  │ Yep, 58 MiB on Mac. │ │
│        │      Saved locally   │                  └─────────────────────┘ │
│  Diag  │                      ├──────────────────────────────────────────┤
│  Sets  │                      │  Message...                      [Send]  │
└────────┴──────────────────────┴──────────────────────────────────────────┘
```

| Area | What you get in Rune |
| --- | --- |
| Navigation and discovery | Slim folder rail (`All`, `Unread`, `Pinned`, `Drafts`, `Muted`, `Archived`), chat search, global message search across chats, **New chat** search by contact or `@username`, **Saved Messages** shortcut, sorting, connection state banner, online/last-seen status, and right-click context menus (pin, mute, unread, archive, clear draft, copy name). |
| Reading and messaging | Private chats, Groups, read-only Channels, and Supergroup Forum Topics (per-topic draft isolation). Drag-select copying, TDLib rich text entities (bold, italic, monospace code, preformatted blocks, spoiler, links, mentions), markdown formatting on send, reply/quote, forward picker, quick emoji reactions, pinned message banner, jump-to-message with highlight, interactive poll voting, pin/unpin message, in-place Edit and Delete, Join/Leave chat, server draft sync, and right-click bubble menus. |
| Files, media, and safety | Chat Info with shared files, photo/document uploads with captions, drag-and-drop attachments, clipboard image paste (`Cmd+Shift+V` on macOS), inline photo thumbnails and image viewer (BMP + OS fallback converters on macOS, Linux, and Windows), Voice/Video/Video note/Sticker cards with downloads and **Open in player**, safe 16 KiB text previews, and a confirmation prompt before opening any web link. |
| Settings and diagnostics | Local Settings (`~/Library/Application Support/TeleRush/settings.json` on macOS) for appearance, text size, density, sidebar width, and send shortcut, plus the on-demand Resources & Diagnostics panel (`Cmd+Shift+D`). |

### Keyboard shortcuts

| Shortcut | What it does |
| --- | --- |
| `Cmd+1` to `Cmd+6` | Switch sidebar folders (`All`, `Unread`, `Pinned`, `Drafts`, `Muted`, `Archived`) |
| `Alt+Up` / `Alt+Down` | Move to the previous or next chat in the filtered list |
| `Cmd+K` | Focus chat search (switches back to sidebar on narrow windows) |
| `Cmd+F` | Open and focus in-chat message search |
| `Cmd+Shift+V` | Stage a PNG image from the clipboard for sending (macOS) |
| `Cmd+,` | Open Settings |
| `Cmd+Shift+D` | Toggle Resources & Diagnostics |
| `Escape` | Close the open dialog, viewer, confirmation, Settings, or Diagnostics |

## Trying your real Telegram account

> [!CAUTION]
> Launching Rune without `--demo` connects to your real Telegram account. Messages and files you send go to real people, and loading history or media uses your network connection (or mobile data). If you just want to explore the UI, pass `--demo`.

1. Build Rune as shown above and set up the [local TDLib library](native/tdlib/README.md). Confirm it works with `./app/target/release/telerush-rune --tdlib-check` (this does not connect to Telegram).
2. Packaged builds include TeleRush's application API pair at build time. Source builds can reuse an existing API pair stored in Keychain; without either one, that build will not connect.
3. Open TeleRush (or run `./app/target/release/telerush-rune`):

   ```sh
   ./app/target/release/telerush-rune
   ```

4. Rune connects automatically on launch. An embedded build uses its built-in pair without reading API credentials from Keychain, and stores the TDLib database key locally at `~/Library/Application Support/TeleRush/database.key` (`0600`) so no Keychain prompt is needed for the database key. If you already signed in before, your session may reopen without needing a new QR scan.
5. If a QR code appears, open Telegram on your phone, go to **Settings > Devices > Link Desktop Device**, and scan it. If you use two-step verification, enter your password only inside the password field. Never share a login QR code or screenshot.

Closing the window keeps your session ready for next time. Logging out only confirms that TeleRush cleared things locally; it cannot guarantee the session is revoked on Telegram's servers. Check **Settings > Devices** on your phone and end any leftover TeleRush session there (even if you cancelled a QR scan). Take a quick look at [SECURITY.md](SECURITY.md) before testing and [PRIVACY.md](PRIVACY.md) for how local storage, logout cleanup, and notifications work.

<details>
<summary><strong>Tips for the live inbox, file limits, read receipts, and notifications</strong></summary>

Try **Saved Messages** first for a safe private test. Double-check the chat title before sending, then check your phone to confirm the message arrived. Close the window, reopen with `--login`, and click **Connect** to test session restore.

The live inbox supports private chats, regular groups, read-only broadcast channels, supergroup forum topics, and archived chats (`chatListArchive`). Secret chats are not supported. Use the history controls to load older messages, jump to a specific pinned/quoted/search message, or return to the latest messages. A gap in local history does not mean Telegram deleted anything.

Read receipts only fire for incoming messages visible on screen when the Rune window regains focus. Scrolling while the window stays focused does not send a read receipt right now (details in [PRIVACY.md](PRIVACY.md)).

File size checks happen before upload: up to 10 MiB for JPEG/PNG photos and 20 MiB for documents. Keep the file untouched until the upload finishes. Downloads export up to 20 MiB into `~/Downloads/TeleRush-*.download` (that cap applies to the exported file, not total network traffic or TDLib cache). Treat incoming files as untrusted.

Desktop notifications are optional and only appear while TeleRush is open. Alerts hide the sender, chat, and message text. If macOS blocks the banner, check Focus and System Settings > Notifications. Local AppleScript notifications may show up under Script Editor instead of TeleRush.

</details>

## Useful flags

| Flag | What happens |
| --- | --- |
| `(no flags)` | On Blood, Iced, and Slint, opens the offline demo. On Rune, opens directly to login/chat and auto-connects (same as `--login`). |
| `--demo` | On Rune, opens the offline demo with 1,000 fake chats (100,000 messages each, 256 shown at a time). |
| `--empty` | Opens a blank 1000 × 700 window for baseline memory checks (works on all four prototypes). |
| `--tdlib-check` | Runs a quick offline TDLib `getTextEntities` parser test without opening a window (needs the [local TDLib build](native/tdlib/README.md)). |
| `--tdlib` | Runs `--tdlib-check` first, then opens the offline demo. Still no Telegram login. |
| `--login` | Explicitly opens Rune's login/chat window (now the default when launched with no flags). |

## Project layout & local checks

```text
telerush/
├── app/             # Rust + Rune (leading candidate; live default, --demo offline)
├── prototypes/
│   ├── blood/       # Blood ui.app (see prototypes/blood/README.md)
│   ├── iced/        # Rust + Iced 0.14 (see prototypes/iced/README.md)
│   └── slint/       # Rust + Slint 1.19.1 (see prototypes/slint/README.md)
├── fixtures/        # Shared fake chat generator (see fixtures/README.md)
├── native/tdlib/    # Local TDLib 1.8.72 build & smoke test (see native/tdlib/README.md)
├── benchmarks/      # Launch sampler, runner, and RAM reports (see benchmarks/README.md)
├── docs/branding/   # Brand assets (SVG wordmarks, app icon, social preview)
└── release/         # Offline local packaging & license checks (see release/README.md)
```

Run these quick offline checks from the project root without opening any window:

```sh
cargo test --offline --locked --manifest-path fixtures/Cargo.toml
python3 -B -m unittest discover -s benchmarks
```

You can also recompute benchmark summaries from a local CSV without launching apps: `python3 -B benchmarks/compare.py --summary <csv>`. For building or testing each prototype individually, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Where the project is headed

```mermaid
flowchart LR
    S1["1. Four offline demos<br/>& 176 RAM tests (Done)"] --> S2["2. Virtualize Blood<br/>sidebar (Next)"]
    S2 --> S3["3. Measure idle RAM,<br/>CPU & scroll speed"]
    S3 --> S4["4. Pick the final<br/>desktop toolkit"]
```

If you want to pitch in, these are the most helpful things we still need:

- Virtualizing Blood's sidebar so we can compare it fairly against Rune on the same 1,000-chat list.
- Measuring sustained idle RAM and CPU, startup time, and scrolling smoothness.
- Testing keyboard navigation and VoiceOver across light and dark macOS appearance.

Check [ROADMAP.md](ROADMAP.md) for the full plan, [CONTRIBUTING.md](CONTRIBUTING.md) for offline build rules, and [DESIGN.md](DESIGN.md) for interface checks.

## Docs & links

| Document | What is inside |
| --- | --- |
| [ROADMAP.md](ROADMAP.md) | What is done, what is next, and live testing scope |
| [DESIGN.md](DESIGN.md) | Colors, spacing, keyboard controls, and acceptance checks |
| [BRANDING.md](BRANDING.md) | Official brand identity, color tokens, logo assets, and voice guidelines |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Offline build rules, prototype commands, and how to report changes |
| [SECURITY.md](SECURITY.md) | Account safety, Keychain/API handling, local data, and private reporting |
| [PRIVACY.md](PRIVACY.md) | Storage, diagnostics polling, logout cleanup, and current limits |
| [CHANGELOG.md](CHANGELOG.md) | Alpha status and unreleased Rune updates |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Community expectations |
| [benchmarks/2026-12-27-ram.md](benchmarks/2026-12-27-ram.md) | Full RAM benchmark report and setup details |
| [release/README.md](release/README.md) | Local Apple Silicon packaging steps and release checklist |

## Status and license

TeleRush is an early alpha, experimental project. GitHub Releases bundle artifacts across three platforms:

- **macOS (Apple Silicon, primary benchmarked platform):** `TeleRush-<tag>-arm64.dmg` and `TeleRush-<tag>-arm64.zip` containing `TeleRush.app` (`io.github.fajrizky.telerush`). Builds are ad-hoc signed for personal testing, not Developer ID signed or notarized by Apple.
- **Linux (`x86_64`, early/experimental):** `TeleRush-<tag>-linux-x86_64.tar.gz` (`telerush-rune` + `libtdjson.so`).
- **Windows (`x86_64`, early/experimental):** `TeleRush-<tag>-windows-x86_64.zip` (`telerush-rune.exe` + `tdjson.dll`).

Checksums are published alongside each release in `SHA256SUMS`. You can also build locally from source with the offline commands above. Note that Linux and Windows builds have not yet been benchmarked or tested against live sessions to the same depth as Apple Silicon macOS.

The project lives at `Fajrizky/telerush` and is open source under the [Apache-2.0](LICENSE) license. If you plan to ship the Slint prototype yourself, check [prototypes/slint/README.md](prototypes/slint/README.md) first because Slint has its own licensing rules.
