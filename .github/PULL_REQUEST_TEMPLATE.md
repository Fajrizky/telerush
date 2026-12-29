## Summary

Describe what changed and why. Link any related issues.

## Affected area

- [ ] `app` (Rune desktop app)
- [ ] `prototypes/iced`
- [ ] `prototypes/slint`
- [ ] `prototypes/blood`
- [ ] `fixtures`
- [ ] `benchmarks`
- [ ] `release`
- [ ] `native/tdlib`
- [ ] Documentation / CI / repository scaffolding

## Offline checks run

Record the commands run and their results (see `CONTRIBUTING.md`):

- [ ] `cargo fmt --check` (in affected Rust prototype)
- [ ] `cargo test --offline --locked` (in affected Rust prototype)
- [ ] `cargo test --offline --locked --manifest-path fixtures/Cargo.toml`
- [ ] `python3 -B -m unittest discover -s benchmarks`
- [ ] `python3 -B -m unittest discover -s release`
- [ ] `python3 -B native/tdlib/smoke.py` (if `native/tdlib` changed)

## UI and keyboard verification (if applicable)

Build success alone does not verify UI behavior. For interface changes, record:

- Controls tested and observed results:
- Keyboard navigation (Tab, Arrows, Return, Escape, focus visibility):
- Appearance and layout (Light/Dark/System, narrow width):

## Privacy and safety checklist

- [ ] Uses synthetic inputs only (no real chats, contacts, exports, or Telegram credentials)
- [ ] Does not run `--login` in automated tests or CI
- [ ] Keeps message text, file paths, and secrets out of logs and accessibility labels
- [ ] Adds no telemetry or unintended network/lockfile changes
