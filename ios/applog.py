#!/usr/bin/env python3
"""applog.py — the app's own unified log, captured for one suite's window.

`xcodebuild` prints what the test runner saw; the app's own NSLog stream —
`[Cratarr page]`, `[Cratarr audio]`, `[Cratarr bridge]` — lands in the simulator's
unified log, and until now nothing read it. That is how 56 launch `TypeError`s sat
under green suites for days. This tool reads it:

    python3 applog.py resolve --dest "iPhone 17" [--devices-json PATH]
    python3 applog.py capture --dest NAME --start 'YYYY-MM-DD HH:MM:SS' --end '...' --out PATH

`resolve` prints the booted device's UDID. It reads `xcrun simctl list devices --json`
(`--devices-json` reads that same JSON from a file instead: a fixture, and a way to see
what simctl said). Only devices whose state is `Booted` count. `--dest booted` means
"the one booted device": more than one booted, or none, exits 3 naming the count and the
names — it never picks one silently, because this Mac really does carry two booted
devices at a time. A named destination is matched exactly against the booted devices;
no match exits 3 naming the name and what is booted.

`--start` and `--end` are in the simulator's own clock, not UTC: `log show` parses local time, and
a UTC string asked for here reads an hour off on this Mac (measured 2026-12-28 — the capture was
still readable and still scanned clean, about the wrong window). `ios/check.sh` records the window
with `date`, not `date -u`, for that reason.

`capture` resolves the device, then runs
`xcrun simctl spawn <udid> log show --start <start> --end <end> --predicate 'process == "Cratarr"' --style compact`
and writes stdout to --out. It prints exactly one quotable line.

It fails closed. A `log show` that exits non-zero exits 1 with stderr's first line; a
capture that holds no line after the log's own header exits 1 saying the run's app log
could not be read and why. A capture that cannot be read must never look like a clean
scan. It runs no simulator itself: one iOS job at a time, and capture is what the check
calls after a suite has already run.
"""
import argparse
import json
import subprocess
import sys

PREDICATE = 'process == "Cratarr"'
HEADER = "Timestamp"


def die(msg, code):
    print(msg, file=sys.stderr)
    sys.exit(code)


def device_list(path):
    """The (name, udid) pairs simctl reports, from a fixture file or the simulator."""
    if path:
        try:
            with open(path, "r", encoding="utf-8") as f:
                data = json.load(f)
        except (OSError, ValueError) as e:
            die(f"applog: cannot read the devices JSON at {path}: {e}", 3)
    else:
        try:
            out = subprocess.run(
                ["xcrun", "simctl", "list", "devices", "--json"],
                capture_output=True, text=True, check=True,
            ).stdout
            data = json.loads(out)
        except (subprocess.CalledProcessError, ValueError, OSError) as e:
            die(f"applog: simctl would not say what devices exist: {e}", 3)
    devices = []
    for runtime in (data.get("devices") or {}).values():
        for d in runtime or []:
            if d.get("state") == "Booted" and d.get("name") and d.get("udid"):
                devices.append((d["name"], d["udid"]))
    return devices


def resolve(dest, devices):
    """The booted device for --dest, or exit 3 saying why not."""
    if dest == "booted":
        if len(devices) == 1:
            return devices[0]
        names = ", ".join(sorted(n for n, _ in devices))
        die(
            f"applog: expected the one booted device, found {len(devices)} ({names})"
            + (" — name one with --dest" if devices else " — boot a simulator first"),
            3,
        )
    matches = [(n, u) for n, u in devices if n == dest]
    if len(matches) > 1:
        udids = ", ".join(sorted(u for _, u in matches))
        die(
            f"applog: {len(matches)} booted devices are named '{dest}' ({udids})"
            " — the capture must not guess between them",
            3,
        )
    if matches:
        return matches[0]
    names = ", ".join(sorted(n for n, _ in devices)) or "none"
    die(f"applog: no booted device named '{dest}' — booted: {names}", 3)


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("resolve", "capture"):
        p = sub.add_parser(name)
        p.add_argument("--dest", required=True)
        p.add_argument("--devices-json")
        if name == "capture":
            p.add_argument("--start", required=True)
            p.add_argument("--end", required=True)
            p.add_argument("--out", required=True)
    args = ap.parse_args(argv)

    name, udid = resolve(args.dest, device_list(args.devices_json))
    if args.cmd == "resolve":
        print(udid)
        return 0

    cmd = [
        "xcrun", "simctl", "spawn", udid, "log", "show",
        "--start", args.start, "--end", args.end,
        "--predicate", PREDICATE, "--style", "compact",
    ]
    try:
        r = subprocess.run(cmd, capture_output=True, text=True)
    except OSError as e:
        die(f"applog: could not run log show on {name}: {e}", 1)
    if r.returncode != 0:
        first = (r.stderr or "").strip().splitlines()
        die(f"applog: log show failed on {name}: {first[0] if first else r.returncode}", 1)
    try:
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(r.stdout)
    except OSError as e:
        die(f"applog: could not write the capture to {args.out}: {e}", 1)
    lines = [l for l in r.stdout.splitlines() if l.strip()]
    body = [l for l in lines if not l.startswith(HEADER)]
    if not body:
        die(
            f"applog: the run's app log could not be read from {name}: "
            f"{len(lines)} header-only line(s), no log line after '{HEADER}' — "
            "the capture cannot be scanned and must not read as a clean scan",
            1,
        )
    print(
        f"applog: {len(body)} line(s) from Cratarr on {name} ({udid}), "
        f"{args.start} .. {args.end}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
