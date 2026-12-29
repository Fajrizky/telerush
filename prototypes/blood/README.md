# TeleRush · Blood

Native `ui.app` demo for Apple Silicon, macOS 15+ with Clang 16+. Run
commands here, not in `app/`. The wrapper keeps Blood's database and
package cache in `.cache/`, beside the pinned compiler.

## Bootstrap once (network required)

In a fresh directory with these sources and `app/package.lock`, use:

```sh
set -eu
mkdir -p .cache
(
  cd .cache
  archive=blood-0.0.25-macos-arm64.tar.gz
  curl -fsSL "https://github.com/anomalyco/blood/releases/download/v0.0.25/$archive" -o "$archive"
  echo "d480f13c805a11a829297fd5dcc9cb0cef71fbcbbacae87725dd3edaabdbe566  $archive" | shasum -a 256 -c -
  tar tvzf "$archive" > entries.txt
  awk '$1 !~ /^[-d]/ || $NF ~ /(^\/|(^|\/)\.\.(\/|$))/ {exit 1}' entries.txt
  tar xzf "$archive"
)
sh local.sh --version
sh local.sh pkg fetch
```

The included lock was generated with `sh local.sh pkg lock`. The compiler
includes `.cache/share/skill/SKILL.md`, `pkg.sig` and `sh local.sh guide ui`.
No installer, global toolchain or shell profile changes are needed.

## Offline verification and launch

```sh
BLOOD_OFFLINE=1 sh local.sh test
BLOOD_OFFLINE=1 sh local.sh build -o ../.cache/telerush-blood
./.cache/telerush-blood
./.cache/telerush-blood --empty
```

Optional: after building TDLib 1.8.72 as described in `../../native/tdlib/`,
run `./.cache/telerush-blood --tdlib-check` for a headless synchronous
`getTextEntities` probe. `--tdlib` runs the same probe before opening
the window and can be combined with `--empty`. Both require the binary
at the build location above and the versioned dylib in
`../../native/tdlib/.cache/build-1.8.72/`. Failure exits nonzero without
opening a window. Success prints `TELERUSH_TDLIB_OK` and keeps the library
loaded until exit. Neither mode creates a client or logs in. Without
either flag, TDLib is not loaded.

Both windows start at 1000 × 700 logical points. `--empty` skips chat
allocation and draws only the background. Normal mode opens Chat 0.
Select from 1,000 sidebar buttons; scroll the current page or use Older,
Newer and Latest. Each chat has 100,000 synthetic messages. The page
stores up to 256 ascending entries including local sends, displayed
**newest first**. Header positions are one-based, fixture IDs zero-based.
Send appends locally and returns to the latest page. Switching chats
clears the draft. Nothing is persisted or sent over the network.

The sidebar is not virtualized. Line breaks use a simple space-based
heuristic; long unbroken input may overflow. Media markers are text.
Tests cover fixture vectors and state transitions, not native rendering,
scrolling, input handling or IME behavior.
