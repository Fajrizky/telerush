# TeleRush roadmap

## Completed offline

- Built Blood, Rune, Iced and Slint demos with deterministic synthetic chat histories.
- Added a synchronous TDLib parser check without authentication.
- Recorded [176 launches](benchmarks/2026-12-27-ram.md) under the original project name, Layang. These samples measure memory near launch, not idle usage or synchronization.

## Next decisions

1. Compare Blood and Rune with similar sidebar virtualization.
2. Measure sustained idle memory and CPU, time to interaction, and scrolling frame times.
3. Choose the desktop stack based on those results and maintenance costs.

## Account testing

Only Rune's live path (default launch or `--login`) may connect to Telegram;
pass `--demo` for the offline synthetic sandbox. Keep the live inbox separate
from synthetic chats. Verify session restoration, paging, delivery, file
transfers, notification permissions and logout on a trusted device. Synthetic
tests cannot establish server delivery or banner display. Experimental alpha
prereleases are published on GitHub Releases for macOS, Linux, and Windows,
while production signing/notarization and general distribution remain gated.
