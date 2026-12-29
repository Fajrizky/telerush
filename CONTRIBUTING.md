# Contributing to TeleRush

Keep demos and automated tests offline. Use the same synthetic
fixtures and interaction sequence across demos. Never import real chats,
contacts, account data, or Telegram credentials.

For Rune login changes, use synthetic authorization events and fake Keychain
operations. Check that invalid input never triggers a write and that a failed
write prevents connection. Verify that the API hash stays out of the
accessibility tree and that cancelling clears the form. Cover QR
replacement, password rejection, cancellation, session restoration and
local logout and failed logout. Do not run `--login` in automation. A parser check cannot
establish that account authentication works. Only the account owner should
test against Telegram, without screen recording or diagnostic dumps.

For live inbox changes, use synthetic TDLib JSON and Rune runtime events.
Never load a real session, submit a message, display a system notification,
or call the file picker in tests. Use isolated temporary directories for
file tests. Include late responses after a chat switch, repeated updates,
delivery failures and logout. Keep message text and paths out of logs.

## First local check

Run commands from the project root. With Rust, Cargo and Python 3, you can
test the fixture generator and the benchmark scripts without opening a window:

```sh
cargo test --offline --locked --manifest-path fixtures/Cargo.toml
python3 -B -m unittest discover -s benchmarks
```

The [fixture contract](fixtures/README.md) defines 1,000 chats with 100,000
synthetic messages each. A history window holds at most 256 messages. If you
change the formula, update both the Rust and Blood sample tests.

## Build one prototype

The desktop comparison targets Apple Silicon. Use Xcode Command Line Tools
and a local dependency cache. For the main Rune desktop app, run the commands
from `app/`. For the comparison prototypes, set `proto` to `iced` or `slint`
and run from `prototypes/$proto`.

```sh
(
  set -e
  cd app
  cargo fmt --check
  cargo test --offline --locked
  cargo build --offline --locked --release
)
```

Launch the demo with `./app/target/release/telerush-rune --demo`.
If Cargo reports zero tests, record that result and verify the behavior in
the running app. A successful build alone does not test the interface.

For [Blood](prototypes/blood/README.md), use the pinned local compiler.
The following commands assume you have already completed setup:

```sh
(
  set -e
  cd prototypes/blood
  export BLOOD_OFFLINE=1
  sh local.sh test
  sh local.sh build -o ../.cache/telerush-blood
)
```

Launch `./prototypes/blood/.cache/telerush-blood` for the Blood demo.
Neither demo path needs TDLib by default. If you change the
[native integration](native/tdlib/README.md), run `python3 -B native/tdlib/smoke.py`
and pass `--tdlib-check` to each affected binary. Expect `TELERUSH_TDLIB_OK`
and exit 0 without a window. This checks text parsing only.

## Report a change

Describe what changed, how to reproduce it, what you expected, and what you
observed. Include the prototype name, relevant commands and results. For a
UI change, follow [DESIGN.md](DESIGN.md). Record the input and result for each
affected control, including keyboard use. Share only synthetic examples.

For performance changes, follow the [measurement protocol](benchmarks/README.md).
The full runner opens windows repeatedly. For a review without launching
apps, use `--summary` with a local CSV. Report the sample count, median,
range and failures for each mode separately. Distinguish physical footprint
from RSS and note whether the run loaded TDLib.

## Reproduce a build

- Record the source snapshot, macOS version, CPU architecture, Rust and Cargo
  versions, native toolchain and SDK versions, build profile, and flags.
- Match those settings on repeat runs. Keep `Cargo.lock` files with the source
  and cache the locked dependencies before disconnecting. `--locked` prevents
  lockfile changes; it does not disable network access.
- If offline resolution fails, identify the missing package before fetching
  anything. Report differences in setup rather than updating dependencies
  to make a comparison pass.

Keep work local. Follow [SECURITY.md](SECURITY.md) before sharing anything.
