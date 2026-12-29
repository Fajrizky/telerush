"""Print one macOS process sample as CSV; never emit command diagnostics."""

import argparse
import csv
from datetime import datetime, timezone
from decimal import Decimal
import platform
import re
import subprocess
import sys


def parse_ps(text):
    match = re.fullmatch(r"\s*(\d+(?:\.\d+)?)\s+(\d+)\s*", text, re.ASCII)
    if not match:
        raise ValueError("Invalid process sample")
    return match.group(1), int(match.group(2))


def parse_footprint(text):
    matches = re.findall(
        r"^[ \t]*(?:physical[ \t]+|phys_)?footprint:[ \t]*(\d+(?:\.\d+)?)"
        r"[ \t]*(bytes?|B|[KMGT]i?B?)[ \t]*\r?$",
        text, re.IGNORECASE | re.MULTILINE | re.ASCII,
    )
    if len(matches) != 1:
        return None
    value, unit = matches[0]
    return round(Decimal(value) * 1024 ** "BKMGT".index(unit[0].upper()))


def capture(argv):
    try:
        return subprocess.run(
            argv, check=True, timeout=10, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env={"LC_ALL": "C"}, encoding="ascii", errors="replace",
        ).stdout
    except (OSError, subprocess.SubprocessError):
        return ""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--label", required=True)
    parser.add_argument("--mode", choices=("empty", "demo"), required=True)
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("macOS required")
    if not 0 < args.pid <= 2147483647:
        parser.error("Expected a positive PID")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,47}", args.label):
        parser.error("Use a short alphanumeric label with optional '-' or '_'")

    pid = str(args.pid)
    timestamp = datetime.now(timezone.utc).isoformat()
    try:
        cpu, rss = parse_ps(capture(["/bin/ps", "-p", pid, "-o", "%cpu=,rss="]))
    except ValueError:
        parser.error("Process unavailable or ps output unsupported")
    footprint = parse_footprint(capture(["/usr/bin/footprint", "-p", pid]))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["utc", "label", "mode", "macos", "arch", "pid",
                     "ps_cpu_pct", "ps_rss_kib", "physical_footprint_bytes"])
    writer.writerow([timestamp, args.label, args.mode, platform.mac_ver()[0],
                     platform.machine(), pid, cpu, rss, footprint])


if __name__ == "__main__":
    main()
