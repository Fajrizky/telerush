# Changelog

This changelog records candidate status, not a published release history.

## [Unreleased]

- Redesigned the Rune sidebar with a slim vertical folder rail (`All`,
  `Unread`, `Pinned`, `Drafts`, `Archived` in demo / `Muted` in live), compact
  header and search bar, 2-line chat rows with calm monogram badges, draft
  previews, unread pills, and `Cmd+1`..`Cmd+5` / `Alt+Up`/`Alt+Down`
  shortcuts.
- Added real-time chat search, chat sorting, in-chat message search (`Find`,
  `Cmd+F`), native text selection and copy-paste, inline code and fenced code
  blocks, confirmed external links (`Open external link?`), and contextual
  message actions (Reply in demo, Copy, Edit, Delete, Retry).
- Added richer chat metadata (timestamps, centered date dividers, sent/read
  and edited indicators, unread and muted states), Chat Info with shared
  files, drag-and-drop file validation, and an in-app Attachment Viewer with
  safe `O_NOFOLLOW_ANY` 16 KiB UTF-8 text previews.
- Added persistent Settings (`~/Library/Application Support/TeleRush/settings.json`,
  `0o600`, `O_NOFOLLOW_ANY`) covering Appearance, Text size, Message density,
  Sidebar width, and Send shortcut (`Cmd+,`).
- Replaced replaceable text toolbar buttons with GPU-rendered 24x24 Bezier
  vector icons while keeping 44x44 pt hit areas and VoiceOver labels.
- Added an on-demand **Resources & Diagnostics** panel (`Cmd+Shift+D`) with
  staggered live polling (Pause/Resume, zero overhead when closed or paused),
  CPU and macOS Physical Footprint / RSS sparklines, disk usage bar, and
  process breakdown.
- Fixed macOS title-bar traffic-light clearance in demo mode (`full_size_content: false`),
  header action alignment, search placeholder vertical centering, and monogram
  vertical fit.

## 0.1.0-alpha (candidate, not published)

- Added an offline, local-only Apple Silicon packaging flow for `TeleRush.app`.
- The candidate is ad-hoc signed and not notarized; it is not a production
  release.
- Bundle/Mach-O minimum OS is macOS 27.2. Runtime compatibility on macOS 27.2
  or any lower version has not been validated.
- Rune login remains opt-in. Packaged builds can embed the owner's TeleRush
  API credentials so QR-login users need not provide developer credentials;
  builds without embedded credentials may use an existing stored pair, or
  report that the build is not configured.
  The private build input file is not bundled. The embedded API hash is
  extractable and presents application-level abuse risk. Account passwords,
  two-step verification credentials, and TDLib sessions are never compiled
  into the app. Connecting communicates with Telegram; no telemetry
  implementation is present.
- Logout cleanup removes TDLib database/files and the database-key after
  confirmed local closure, but preserves API credentials and exported
  Downloads.

Release gates and known limitations are listed in
[release/README.md](release/README.md). Privacy details are in
[PRIVACY.md](PRIVACY.md).
