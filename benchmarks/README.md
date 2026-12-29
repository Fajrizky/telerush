# Offline macOS comparison

## Quick fixed-offset trial

From `benchmarks/`, prepare the four release builds first: `prototypes/{rune,iced,slint}/target/release/telerush-{name}`
and `prototypes/blood/.cache/telerush-blood` relative to the project root. Use
the same offline Mac, synthetic fixture, display and power settings throughout.
Use only offline, no-login TDLib builds. Keep build IDs and settings separately.

```sh
mkdir -p raw
python3 -B compare.py --output raw/trial.csv
python3 -B compare.py --summary raw/trial.csv
# Smaller selection; repeat selectors to include multiple values.
python3 -B compare.py --app rune --app iced --mode empty --variant ui --runs 2 --seconds 3 --output raw/subset.csv
```

Default: 4 apps × `empty` (`--empty`) / `demo` (no mode flag) × `ui`
(no TDLib flag) / `tdlib` (`--tdlib`). Round 0 warms each cell once;
rounds 1–10 measure independent launches, rotating the first app each round
within each mode/variant. That's 176 launches, at least 8m48s at +3s for
successful runs, plus probe/cleanup overhead. The runner terminates and
reaps only the child it launched. No existing CSV is overwritten. Without
`--output` look in `raw/compare-<UTC>.csv`.

`utc` marks the launch attempt. `seconds` is the target delay from immediately
before spawn; `sample_offset_s` is the actual monotonic offset at the single
`ps` probe. The footprint read follows it. **Neither readiness nor idle is
measured.** TDLib runs require a flushed standalone `TELERUSH_TDLIB_OK` line
on stdout; it is not a UI readiness signal. Child diagnostics are not exported.
Check `status` for `launch_failed`, `exited`, `ps_failed`, or `missing_marker`.
Only `ok` measured rows contribute values. Reports show valid/attempted rows
and per-metric valid counts, median and min–max by cell and target delay.
Missing footprint stays blank, never replaced with RSS. Keep one environment
per CSV. Ctrl-C preserves completed rows; summaries count recorded attempts
only. Review warmup failures and incomplete groups before comparing results.

## Manual sampler

Run from this directory against an **already running** release app. Set `PID`
to the verified numeric GUI process ID. Use a non-personal build/scenario/run
label; never include paths, account names or conversation data.

```sh
python3 -B sample.py --pid "$PID" --label native_idle_01 --mode demo
```

Each invocation prints a CSV header and one row. UTC marks the start of
sampling. `macos` and `arch` describe the sampler; independently verify the app
uses the intended native architecture. `ps_cpu_pct` is macOS `ps`'s recent
CPU estimate, not a fixed-window average or capped at 100%. `ps_rss_kib` is
resident memory, **not** physical footprint. `footprint -p` runs after `ps`;
its displayed current footprint is converted using binary units, retaining
only the precision of the displayed value. A blank means unavailable, denied,
timed out or unrecognized. Report RSS separately as fallback, never substitute
it in a footprint series. No elevation, process names, paths or command output
are needed. A missing `ps` sample fails without a row. Keep the process alive
through both reads; discard runs with exits or PID reuse. Only one PID is
measured; note any helper processes as a comparison limitation.

## Protocol

1. Use optimized release builds without a debugger, on the same Mac, OS,
   power profile, display refresh rate, window size and scaling. Record build
   IDs, architecture, fixture version and settings. Disable networking and
   TDLib. Compare an empty shell (`empty`) and the same fixed synthetic
   conversation fixture (`demo`) separately.
2. Warm up once per build/mode, then collect **10 independent launches per
   build, mode and applicable scenario**, alternating build order. Reset the
   fixture and initial view before each launch. Keep cache policy constant;
   these are process launches, not guaranteed cold starts.
3. Startup: use a separate launcher timestamp and app signpost on the same
   monotonic clock, ending at the first presented, interactive shell or fully
   populated demo view. Document the precise marker. PID appearance, window
   creation and this sampler cannot establish readiness. If instrumentation
   is missing, mark startup unavailable rather than inferring it from CSV.
4. Idle: after readiness leave the foreground view untouched for 30 seconds,
   then sample at 5-second intervals for 60 seconds, labeling each observation.
   Repeat for each mode and each distinct resting view. Record actual times;
   skip missed ticks rather than overlapping probes. Summarize CPU, RSS and
   available footprint separately per run. Probes can perturb idle CPU.
5. Frames: in separate launches capture a local Instruments animation trace
   for a fixed 30-second interaction per scenario (window resizing in both
   modes; identical list scrolling and conversation switching in demo).
   Replay the same gesture timing and distances. Record presented-frame
   intervals, p95 and missed refresh deadlines per scenario. Do not run the
   memory probe during tracing. Static idle FPS is not a frame benchmark.
   Mark unsupported scenarios or missing presentation data unavailable.
6. Retain raw sanitized rows locally. Report per-scenario median and range
   across run summaries, valid counts and failures; never pool modes. Keep
   any later TDLib-enabled measurements in a separate series with its own
   baseline and process boundary. No measured results are included here.
