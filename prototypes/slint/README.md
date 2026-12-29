# TeleRush · Slint

Standalone macOS prototype using Rust, Slint 1.19.1 (winit + FemtoVG) and
`telerush-fixtures` 0.1.0. Build from this directory with
`cargo build --release --locked -j 2`. Cargo needs registry access on a
cold cache. The app has no account, network service, telemetry or persistence.

- `./target/release/telerush-slint`: 1000 × 700 logical pixels, Chat 0,
  indices 99744–99999. Choose any of 1000 chats in the scrolling sidebar.
  Scroll within the current page; Older/Newer loads the adjacent page.
  Reopening a chat jumps to its latest page.
- `./target/release/telerush-slint --empty`: same preferred size, blank window.

Only the active page (up to 256 rows) is generated from the 100000 synthetic
messages per chat. All chat labels are prepared at startup. Send or Return
appends trimmed, nonblank text in memory and returns to the newest page.
Local additions are retained per chat until exit, not capped by the display
window. Switching chats clears unsent input. Media markers remain plain text.
There is no first-present instrumentation.

`cargo fmt --check && cargo test --locked` checks formatting and exercises
page boundaries, local inserts and chat isolation, not GUI behavior.

## Licensing review before distribution

The intended Apache-2.0 license for application code does not cover Slint.
Check the resolved crate's license files and [Slint licensing](https://slint.dev/pricing)
before shipping. Options to review:

- Royalty-free license for eligible desktop use, with the required Slint
  attribution and other conditions. This prototype has no distribution credit
  screen.
- GPLv3 route if willing to meet copyleft and corresponding source obligations
  for the combined work; not an Apache-only distribution.
- A commercial license under agreed terms if the above are unsuitable.

No redistribution approval is implied. Review dependency notices separately.
