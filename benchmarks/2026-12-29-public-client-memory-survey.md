# Public memory-use evidence for messaging clients

**Research date:** 2026-12-29  
**Purpose:** Put TeleRush's controlled prototype results in context without
presenting unrelated public observations as directly comparable benchmarks.

## Findings

There is no strong, current public benchmark located in this survey that
measures Telegram Desktop and Telegram Web under the same machine, account,
history, workload, and memory metric. Public numbers are mostly user reports
or informal single-machine observations. Treat them as context and hypotheses,
not pass/fail targets.

| Client / scenario | Publicly reported memory | Evidence quality and caveats |
|---|---:|---|
| Telegram Desktop and Telegram Web, idle | About **200–250 MB each** | One informal comparison article, June 2024. It does not document OS build, app/browser versions, process boundary, account size, or metric. The author says “RAM”; do not equate this with macOS physical footprint. |
| Telegram Desktop, ordinary use | About **100–200 MB** | A commenter in a GitHub issue reported this as their usage with GPU disabled. Anecdotal, not a controlled test. |
| Telegram Desktop after viewing images | About **350 MB** | A different commenter in the same issue, on Linux and after scrolling images. Different workload and platform. |
| Telegram Desktop, long/heavy usage | **2–3 GB** | A 2024 macOS user report in a Desktop issue; discussion mentions GIFs/stickers, but does not prove cause or typicality. |
| Telegram Web in a browser | About **182 MB** | One Linux user report, with no browser version, app variant, process accounting, or repeat count. |
| Telegram Web A/K variants | Rough estimates from **50–150 MB** to **200–450 MB** | An August 2026 blog gives inconsistent ranges and does not isolate a reproducible Web A test. Not suitable for quantitative comparison. |
| WhatsApp Desktop / WebView2 | Around **2.09 GB** for the app's summed processes in one Windows 11 report; two web sessions reportedly around **1 GB combined** | November 2026 editorial observation; explicitly not controlled. Process-group sum differs from a single-app physical footprint. |
| Signal Desktop | **600 MB–1 GB** estimated process-group RSS in one Linux issue report | User calculation with shared-memory accounting uncertainty; not a standardized baseline. |

### Interpretation for TeleRush

- TeleRush's existing **58 MiB** result is a launch-time macOS physical
  footprint for its synthetic chat demo with TDLib loaded. It is not an idle
  measurement and cannot be compared directly with the reports above.
- The closest informal Telegram Desktop/Web observation is 200–250 MB idle,
  but its weak methodology makes it a rough reference only. It does suggest
  that a repeated, controlled comparison could be useful; it does not establish
  a target.
- Browser-tab memory must be reported in two ways if possible: the Telegram
  tab/renderer process and the browser's full process tree. Browser baseline,
  shared pages, GPU, and extensions can materially change attribution.
- Telegram Desktop can have multiple helper processes and caches. Report both
  the app process (or process group) and the metric used; do not silently add
  RSS values that double-count shared pages.
- Keep startup, empty shell, populated inbox, image/sticker-heavy chat, and
  sustained idle as separate scenarios. A heavy-use peak is not an idle
  baseline.

## Recommended comparison

Use a dedicated Apple Silicon Mac and record exact app/build/browser versions,
macOS version, architecture, window size, display scaling, and process boundary.
Test Telegram Desktop plus Telegram Web A and Web K in one fixed browser (and
optionally repeat in another browser). Keep the browser open with a baseline
tab-only sample so the browser overhead is visible. Do not use a personal
Telegram account in automated tests; if a live-account observation is needed,
the account owner should conduct it locally and keep chat content out of logs.

For each client, record an empty/resting view and the same fixed conversation
workload, then wait for readiness and 30 seconds before sampling for 60 seconds
at 5-second intervals. Do 10 independent launches, warm up once, alternate
client order, and report median plus min–max and valid sample count. On macOS,
report physical footprint and RSS separately. For web, record renderer/tab
memory and browser process-tree memory separately. Add a distinct scrolling
and media scenario rather than mixing it into idle.

This aligns with the project protocol's distinctions between physical
footprint and RSS, and between launch-time and sustained-idle observations.
Do not claim a direct apples-to-apples result until the same workload and
measurement boundaries have been applied to the external clients.

## Sources

1. Tuexperto, “¿Es mejor la versión web o la app de escritorio de Telegram?”
   (2024-06-12), informal idle estimate for Desktop and Web:
   <https://www.tuexperto.com/2024/06/12/es-mejor-la-version-web-o-la-app-de-escritorio-de-telegram-comparativa-y-diferencias/>
2. Telegram Desktop issue #27673, user comments with contrasting 100–200 MB
   and ~350 MB observations:
   <https://github.com/telegramdesktop/tdesktop/issues/27673>
3. Telegram Desktop issue #28581, user report of 2–3 GB on macOS:
   <https://github.com/telegramdesktop/tdesktop/issues/28581>
4. Reddit, “Best lightweight Telegram client for Linux?” (2024-10-20),
   including an unverified 182 MB Web-tab comment:
   <https://www.reddit.com/r/linuxquestions/comments/1g7mlwx/>
5. Lynxflow (2026-08-29), rough and inconsistent Telegram Web A/K estimates:
   <https://blog.lynxflow.co/en/posts/tg-discord-desktop-vs-web-2026/>
6. Windows Latest (2026-11-02), non-controlled WhatsApp/WebView2 observation:
   <https://www.windowslatest.com/2026/11/02/i-uninstalled-windows-11s-worst-app-the-2gb-ram-eating-whatsapp-and-the-website-does-the-job-with-less-while-mac-users-still-get-a-native-app/>
7. Signal Desktop issue #7706, Linux RSS/process-group estimate:
   <https://github.com/signalapp/Signal-Desktop/issues/7706>

## Existing TeleRush protocol

See [`README.md`](README.md) for the fixed-offset launch protocol and
[`benchmarks/README.md`](README.md) for footprint/RSS definitions and the
separate sustained-idle procedure. Public observations above were not generated
with that protocol.
