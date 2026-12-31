# Working on TeleRush

Read [README.md](README.md) for the current build and [ROADMAP.md](ROADMAP.md)
for open decisions. TeleRush is comparing offline desktop prototypes. The team
has not selected a production toolkit. Keep a change to one prototype unless
the task calls for parity across implementations.

## Choose the right files

| Change | Start here | Preserve |
|---|---|---|
| Synthetic history | [Rust fixtures](fixtures/src/lib.rs) and [porting contract](fixtures/README.md) | Match the Blood generator and sample vectors. Generate only the requested window. |
| Desktop behavior | `app/src/`, `prototypes/{iced,slint}/src/`, or `prototypes/blood/app/` | Keep the blank `--empty` benchmark separate from a user's empty inbox. |
| TDLib check | [Rust probe](native/tdlib/probe.rs), [Blood bridge](prototypes/blood/app/tdlib_probe.c), [Python smoke test](native/tdlib/smoke.py) | Keep the same synthetic request and expected response across languages. |
| Measurements | [Runner](benchmarks/compare.py) and [sampler](benchmarks/sample.py) | Preserve historical results. Record new runs separately. |

## Boundaries

- Work offline by default. Ask before downloading dependencies or changing lockfiles.
  If a cached dependency is missing, report its name and the blocked command.
- Keep demo messages local. Only Rune's live path (default launch or `--login`)
  may start a TDLib session; use `--demo` for the offline sandbox. Only the
  running app may access its own Keychain items. Agents and tests must use
  synthetic inputs and must never read real credentials, connect an account,
  import exports or add telemetry. Follow [SECURITY.md](SECURITY.md) for private
  reports.
- Keep native library paths local and fixed. Treat caches as trusted only on the
  machine that built them. Review any changes to FFI, input validation or storage.
- Edit sources, never generated files under `target/` or `.cache/`. Preserve local
  changes and raw measurements. Do not initialize Git, publish or push without approval.

## Interface work

Read [DESIGN.md](DESIGN.md) before planning an interface. Use antislop during
design and implementation when available. For a new session, follow the
skill's mode selection rules. Do not change a contributor's global settings.
If the skill is unavailable, use the design guide's acceptance checks.

Explain the purpose of any new visual treatment. Confirm new artwork with the
owner first. Use native controls and accessibility APIs. Edit the component
directly rather than writing a script to restyle it.

## Before handoff

Run the [checks for the affected code](CONTRIBUTING.md). Reproduce a bug
before fixing it and keep a regression test where practical. Report changed
paths, commands, exit codes, and anything you could not verify.

For UI changes, record each control tested and what happened. Separate build
success from interaction evidence. Ask before launching a benchmark that takes
keyboard focus. Never infer idle RAM, startup latency or account sync costs
from a fixed-offset demo sample.
