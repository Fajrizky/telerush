"""Compare one fixed-offset sample per macOS launch, not readiness or idle."""

import argparse
import csv
from datetime import datetime, timezone
from itertools import product
import math
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import tempfile
import time

from sample import capture, parse_footprint, parse_ps


HERE = Path(__file__).resolve().parent
ROOT = HERE.parent / "prototypes"
BINARIES = {
    "rune": HERE.parent / "app" / "target" / "release" / "telerush-rune",
    "iced": ROOT / "iced" / "target" / "release" / "telerush-iced",
    "slint": ROOT / "slint" / "target" / "release" / "telerush-slint",
    "blood": ROOT / "blood/.cache/telerush-blood",
}
MODES = ("empty", "demo")
VARIANTS = ("ui", "tdlib")
METRICS = ("physical_footprint_bytes", "ps_rss_kib", "ps_cpu_pct")
FIELDS = ("utc", "macos", "arch", "app", "mode", "variant", "warmup",
          "run", "seconds", "sample_offset_s", "status", *METRICS)


def schedule(apps, modes, variants, runs):
    for run in range(runs + 1):
        shift = run % len(apps)
        for mode, variant, app in product(modes, variants, apps[shift:] + apps[:shift]):
            yield app, mode, variant, run


def stop(child):
    try:
        if child.poll() is None:
            child.terminate()
        child.wait(timeout=3)
    except (subprocess.TimeoutExpired, KeyboardInterrupt) as error:
        child.kill()
        child.wait()
        if isinstance(error, KeyboardInterrupt):
            raise


def measure(app, mode, variant, seconds):
    argv = [str(BINARIES[app])]
    if mode == "empty":
        argv.append("--empty")
    elif app == "rune" and mode == "demo":
        argv.append("--demo")
    if variant == "tdlib":
        argv.append("--tdlib")
    row = {"utc": datetime.now(timezone.utc).isoformat(), "status": "launch_failed"}
    # An anonymous file avoids pipe backpressure; never relay the child's output.
    with tempfile.TemporaryFile() as output:
        start = time.monotonic()
        try:
            child = subprocess.Popen(argv, stdin=subprocess.DEVNULL,
                                     stdout=output if variant == "tdlib" else subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
        except OSError:
            return row
        try:
            time.sleep(max(0, seconds - (time.monotonic() - start)))
            row["status"] = "exited"
            if child.poll() is not None:
                return row
            pid = str(child.pid)
            row["sample_offset_s"] = round(time.monotonic() - start, 6)
            try:
                cpu, rss = parse_ps(capture(["/bin/ps", "-p", pid, "-o", "%cpu=,rss="]))
            except ValueError:
                row["status"] = "ps_failed"
                return row
            footprint = parse_footprint(capture(["/usr/bin/footprint", "-p", pid]))
            if child.poll() is not None:
                return row
        finally:
            stop(child)
        if variant == "tdlib":
            output.seek(0)
            if not any(line.strip() == b"TELERUSH_TDLIB_OK" for line in output):
                row["status"] = "missing_marker"
                return row
        row.update(status="ok", ps_cpu_pct=cpu, ps_rss_kib=rss,
                   physical_footprint_bytes=footprint)
        return row


def summarize(rows):
    groups = {}
    for row in rows:
        key = row["app"], row["mode"], row["variant"], float(row["seconds"])
        if (key[0] not in BINARIES or key[1] not in MODES or key[2] not in VARIANTS
                or not math.isfinite(key[3]) or key[3] <= 0):
            raise ValueError
        if row["warmup"] == "1":
            continue
        if row["warmup"] != "0":
            raise ValueError
        groups.setdefault(key, []).append(row)
    for (app, mode, variant, seconds), group in sorted(groups.items()):
        valid = [r for r in group if r["status"] == "ok"]
        print(f"{app} {mode} {variant} +{seconds:g}s valid={len(valid)}/{len(group)}")
        for metric in METRICS:
            values = [float(r[metric]) for r in valid if r[metric] != ""]
            if not all(math.isfinite(v) and v >= 0 for v in values):
                raise ValueError
            stats = "unavailable"
            if values:
                stats = (f"median={statistics.median(values)} "
                         f"range={min(values)}..{max(values)}")
            print(f"  {metric} n={len(values)} {stats}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", choices=tuple(BINARIES), action="append")
    parser.add_argument("--mode", choices=MODES, action="append")
    parser.add_argument("--variant", choices=VARIANTS, action="append")
    parser.add_argument("--runs", type=int, default=10, help="measured launches per cell (10)")
    parser.add_argument("--seconds", type=float, default=3, help="target sample offset (3)")
    files = parser.add_mutually_exclusive_group()
    files.add_argument("--output", type=Path, help="new CSV (default: raw/compare-<UTC>.csv)")
    files.add_argument("--summary", type=Path, help="summarize existing CSV without launching")
    args = parser.parse_args()
    if args.runs < 1 or not math.isfinite(args.seconds) or args.seconds <= 0:
        parser.error("Expected positive runs and finite positive seconds")
    try:
        path = args.summary or args.output
        if not args.summary:
            if sys.platform != "darwin":
                parser.error("macOS required")
            if path is None:
                stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
                path = HERE / "raw" / f"compare-{stamp}.csv"
                path.parent.mkdir(exist_ok=True)
            apps = list(dict.fromkeys(args.app or BINARIES))
            modes = tuple(dict.fromkeys(args.mode or MODES))
            variants = tuple(dict.fromkeys(args.variant or VARIANTS))
            with path.open("x", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=FIELDS)
                writer.writeheader()
                macos, arch = platform.mac_ver()[0], platform.machine()
                for app, mode, variant, run in schedule(apps, modes, variants, args.runs):
                    row = measure(app, mode, variant, args.seconds)
                    writer.writerow(dict(row, macos=macos, arch=arch, app=app, mode=mode,
                                         variant=variant, warmup=int(run == 0), run=run,
                                         seconds=args.seconds))
                    stream.flush()
        with path.open(newline="") as stream:
            reader = csv.DictReader(stream)
            if reader.fieldnames != list(FIELDS):
                raise ValueError
            summarize(reader)
    except FileExistsError:
        parser.error("Output already exists; choose a new CSV")
    except (OSError, ValueError, TypeError, csv.Error):
        parser.error("Cannot access benchmark files or invalid comparison CSV")
    except KeyboardInterrupt:
        return 130


if __name__ == "__main__":
    sys.exit(main())
